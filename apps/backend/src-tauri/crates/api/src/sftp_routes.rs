//! 运维终端（SSH）SFTP 文件传输 HTTP API
//!
//! 8 条受保护路由挂在 `create_router`（`auth_middleware` + `authz_middleware` 已就绪），
//! 1 条下载流单独装配：**不套 auth 中间件**，靠一次性票据（`sftp_ticket`）鉴权，
//! 与 `/api/ops/ssh/sessions/{id}/ws` 的「独立 State、独立挂载」做法一致。
//!
//! 错误口径（方案 §6.3）：400 参数 / 403 远端拒绝 / 404 不存在 / 409 冲突 /
//! 413 超上限 / 429 并发超限 / 502 远端协议错误 / 503 未启用 / 504 超时。

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, Request};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio_util::io::ReaderStream;
use tracing::debug;

use service::sftp_service::{
    self, SftpCreateDirInput, SftpDeleteInput, SftpDeleteResult, SftpDownloadInput, SftpEntryView,
    SftpFileOpView, SftpListResult, SftpRenameInput, SftpServiceError, SftpUploadResult,
};

use super::auth::UserContext;
use super::response::{ApiError, ApiResponse};
use super::sftp_ticket::{self, DownloadTicket};

/// 下载流每次读取的块大小（与 `SSH_SFTP_CHUNK_BYTES` 默认值一致）
const DOWNLOAD_CHUNK_BYTES: usize = 256 * 1024;

/// 路径 id 解析
fn parse_id(raw: &str) -> Result<i64, ApiError> {
    raw.parse::<i64>()
        .map_err(|_| ApiError::bad_request(format!("无效的ID：{raw}")))
}

/// service 错误 → HTTP 错误（状态码由 `SftpServiceError::http_status` 决定）
fn map_sftp_error(error: SftpServiceError) -> ApiError {
    ApiError::new(i32::from(error.http_status()), error.into_message())
}

/// 客户端 IP（`ConnectInfo` 在部分入口不可用，故为 `Option`）
fn client_ip(connect_info: Option<Extension<ConnectInfo<SocketAddr>>>) -> Option<String> {
    connect_info.map(|Extension(ConnectInfo(addr))| addr.ip().to_string())
}

// ======================== 查询参数 / 请求体 ========================

/// 目录列表查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct SftpListQuery {
    /// 目录绝对路径（缺省为登录用户家目录）
    #[serde(default)]
    pub path: Option<String>,
    /// 是否显示点文件（缺省 false）
    #[serde(default, alias = "showHidden")]
    pub show_hidden: Option<bool>,
    /// 条目上限（缺省取 `SSH_SFTP_MAX_LIST_ENTRIES`）
    #[serde(default)]
    pub limit: Option<usize>,
}

/// 单条属性查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct SftpStatQuery {
    /// 文件绝对路径
    pub path: String,
    /// 是否跟随符号链接（缺省 true）
    #[serde(default)]
    pub follow: Option<bool>,
}

/// 上传查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct SftpUploadQuery {
    /// 目标绝对路径
    pub path: String,
    /// 是否覆盖同名文件（缺省 false → 409）
    #[serde(default)]
    pub overwrite: Option<bool>,
}

/// 下载查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct SftpDownloadQuery {
    /// 一次性票据
    pub ticket: String,
}

/// 审计查询参数
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct SftpFileOpQuery {
    /// 主机 id（缺省查全部主机）
    #[serde(default, alias = "targetId")]
    pub target_id: Option<String>,
    /// 返回条数（缺省 50，最大 500）
    #[serde(default)]
    pub limit: Option<i64>,
}

/// 下载票据响应
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SftpDownloadTicketView {
    /// 一次性票据（放进 `downloadUrl` 的 `ticket` 参数）
    pub ticket: String,
    /// 有效期（秒）
    pub expires_in: u64,
    /// 规范化后的下载路径
    pub path: String,
    /// 可直接用于 `<a href>` 的下载地址（不含 origin）
    pub download_url: String,
}

// ======================== 只读 ========================

/// 目录列表
#[utoipa::path(
    get,
    path = "/api/ops/ssh/targets/{id}/files",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "主机 ID"), SftpListQuery),
    responses(
        (status = 200, description = "目录条目", body = ApiResponse<service::sftp_service::SftpListResult>),
        (status = 400, description = "路径非法", body = ApiError),
        (status = 404, description = "主机或路径不存在", body = ApiError),
        (status = 502, description = "远端 SFTP 错误", body = ApiError),
    )
)]
pub async fn list_files(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    Query(query): Query<SftpListQuery>,
) -> Result<Json<ApiResponse<SftpListResult>>, ApiError> {
    let id = parse_id(&id)?;
    sftp_service::list_dir(
        ctx.user_id,
        id,
        query.path,
        query.show_hidden.unwrap_or(false),
        query.limit,
    )
    .await
    .map(|result| Json(ApiResponse::success(result)))
    .map_err(map_sftp_error)
}

/// 单条属性
#[utoipa::path(
    get,
    path = "/api/ops/ssh/targets/{id}/files/stat",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "主机 ID"), SftpStatQuery),
    responses(
        (status = 200, description = "文件属性", body = ApiResponse<service::sftp_service::SftpEntryView>),
        (status = 404, description = "主机或路径不存在", body = ApiError),
    )
)]
pub async fn stat_file(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    Query(query): Query<SftpStatQuery>,
) -> Result<Json<ApiResponse<SftpEntryView>>, ApiError> {
    let id = parse_id(&id)?;
    sftp_service::stat(ctx.user_id, id, query.path, query.follow.unwrap_or(true))
        .await
        .map(|entry| Json(ApiResponse::success(entry)))
        .map_err(map_sftp_error)
}

/// 文件操作审计列表
#[utoipa::path(
    get,
    path = "/api/ops/ssh/file-ops",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    params(SftpFileOpQuery),
    responses(
        (status = 200, description = "审计列表（时间倒序）", body = ApiResponse<Vec<service::sftp_service::SftpFileOpView>>),
        (status = 500, description = "数据库不可用", body = ApiError),
    )
)]
pub async fn list_file_ops(
    Query(query): Query<SftpFileOpQuery>,
) -> Result<Json<ApiResponse<Vec<SftpFileOpView>>>, ApiError> {
    let target_id = match query.target_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(parse_id(raw)?),
        _ => None,
    };
    sftp_service::list_file_ops(target_id, query.limit)
        .await
        .map(|list| Json(ApiResponse::success(list)))
        .map_err(map_sftp_error)
}

// ======================== 上传 ========================

/// 上传文件（body = 原始字节流）
#[utoipa::path(
    post,
    path = "/api/ops/ssh/targets/{id}/files/upload",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "主机 ID"), SftpUploadQuery),
    responses(
        (status = 200, description = "上传结果", body = ApiResponse<service::sftp_service::SftpUploadResult>),
        (status = 400, description = "目标路径非法", body = ApiError),
        (status = 409, description = "目标已存在且未指定覆盖", body = ApiError),
        (status = 413, description = "超过单文件上限", body = ApiError),
        (status = 504, description = "写入超时", body = ApiError),
    )
)]
pub async fn upload_file(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Query(query): Query<SftpUploadQuery>,
    request: Request,
) -> Result<Json<ApiResponse<SftpUploadResult>>, ApiError> {
    let id = parse_id(&id)?;
    let mut uploader = sftp_service::upload_start(
        ctx.user_id,
        id,
        query.path,
        query.overwrite.unwrap_or(false),
        client_ip(connect_info),
    )
    .await
    .map_err(map_sftp_error)?;

    let mut stream = request.into_body().into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(error) => {
                let message = format!("读取上传流失败：{error}");
                uploader.abort(&message).await;
                return Err(ApiError::bad_request(message));
            }
        };
        if chunk.is_empty() {
            continue;
        }
        if let Err(error) = uploader.write_chunk(&chunk).await {
            let message = error.to_string();
            uploader.abort(&message).await;
            return Err(map_sftp_error(error));
        }
    }

    uploader
        .finish()
        .await
        .map(|result| Json(ApiResponse::success(result)))
        .map_err(map_sftp_error)
}

// ======================== 下载（票据 + 流式） ========================

/// 换下载票据（Bearer 鉴权；票据 60s 内单次有效）
#[utoipa::path(
    post,
    path = "/api/ops/ssh/targets/{id}/files/download-ticket",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    request_body = service::sftp_service::SftpDownloadInput,
    params(("id" = String, Path, description = "主机 ID")),
    responses(
        (status = 200, description = "一次性下载票据", body = ApiResponse<SftpDownloadTicketView>),
        (status = 400, description = "路径非法", body = ApiError),
        (status = 404, description = "主机不存在", body = ApiError),
    )
)]
pub async fn create_download_ticket(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<SftpDownloadInput>,
) -> Result<Json<ApiResponse<SftpDownloadTicketView>>, ApiError> {
    let target_id = parse_id(&id)?;
    // 只在票据里存规范化路径，真正的存在性校验在下载时做（避免这里多建一次连接）
    let path = sftp_service::normalize_path(&input.path).map_err(map_sftp_error)?;
    let ticket = DownloadTicket {
        user_id: ctx.user_id,
        target_id,
        schema: database::current_schema_name(),
        path: path.clone(),
        client_ip: client_ip(connect_info),
    };
    let (token, expires_in) = sftp_ticket::store().issue(ticket);
    let download_url = format!("/api/ops/ssh/targets/{target_id}/files/download?ticket={token}");
    debug!(target_id, user_id = ctx.user_id, path = %path, "SFTP 下载票据已签发");
    Ok(Json(ApiResponse::success(SftpDownloadTicketView {
        ticket: token,
        expires_in,
        path,
        download_url,
    })))
}

/// 下载文件（**无 auth 中间件**，靠一次性票据鉴权）
#[utoipa::path(
    get,
    path = "/api/ops/ssh/targets/{id}/files/download",
    tag = "运维终端",
    params(("id" = String, Path, description = "主机 ID"), SftpDownloadQuery),
    responses(
        (status = 200, description = "文件字节流（application/octet-stream）"),
        (status = 401, description = "票据无效 / 已过期", body = ApiError),
        (status = 404, description = "路径不存在", body = ApiError),
    )
)]
pub async fn download_file(
    Path(id): Path<String>,
    Query(query): Query<SftpDownloadQuery>,
) -> Response {
    let target_id = match parse_id(&id) {
        Ok(id) => id,
        Err(error) => return error.into_response(),
    };
    let Some(ticket) = sftp_ticket::store().consume(&query.ticket, target_id) else {
        return ApiError::unauthorized("下载票据无效或已过期，请重新发起下载").into_response();
    };

    // 下载路由没有 auth 中间件：必须用票据里的 schema 显式还原租户上下文
    let schema = ticket.schema.clone();
    let download = database::with_schema(
        schema,
        sftp_service::download_open(
            ticket.user_id,
            ticket.target_id,
            ticket.path.clone(),
            ticket.client_ip.clone(),
        ),
    )
    .await;
    let download = match download {
        Ok(download) => download,
        Err(error) => return map_sftp_error(error).into_response(),
    };

    debug!(
        target_id = ticket.target_id,
        path = %download.path,
        size = download.size,
        "SFTP 下载开始"
    );
    let stream = ReaderStream::with_capacity(download.reader, DOWNLOAD_CHUNK_BYTES);
    let body = Body::from_stream(stream);
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(value) = HeaderValue::from_str(&download.size.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    if let Ok(value) = HeaderValue::from_str(&content_disposition(&download.file_name)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    *response.status_mut() = StatusCode::OK;
    response
}

/// `Content-Disposition: attachment; filename="..."; filename*=UTF-8''...`（RFC 5987）
fn content_disposition(file_name: &str) -> String {
    let ascii_fallback: String = file_name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || "._-".contains(ch) {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = file_name
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        if ascii_fallback.is_empty() {
            "download.bin".to_string()
        } else {
            ascii_fallback
        },
        encoded
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_disposition_encodes_non_ascii() {
        let header = content_disposition("报告 2026.pdf");
        assert!(header.starts_with("attachment; filename="), "{header}");
        assert!(header.contains("filename*=UTF-8''"), "{header}");
        // 中文按 UTF-8 百分号编码
        assert!(header.contains("%E6%8A%A5"), "{header}");
    }

    #[test]
    fn content_disposition_keeps_ascii_name() {
        let header = content_disposition("app.log");
        assert!(header.contains("filename=\"app.log\""), "{header}");
        assert!(header.contains("filename*=UTF-8''app.log"), "{header}");
    }
}

#[utoipa::path(
    post,
    path = "/api/ops/ssh/targets/{id}/files/dirs",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    request_body = service::sftp_service::SftpCreateDirInput,
    params(("id" = String, Path, description = "主机 ID")),
    responses(
        (status = 200, description = "新建的目录", body = ApiResponse<service::sftp_service::SftpEntryView>),
        (status = 400, description = "名称 / 父目录非法", body = ApiError),
        (status = 409, description = "同名目录已存在", body = ApiError),
    )
)]
pub async fn create_dir(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<SftpCreateDirInput>,
) -> Result<Json<ApiResponse<SftpEntryView>>, ApiError> {
    let id = parse_id(&id)?;
    sftp_service::create_dir(ctx.user_id, id, input, client_ip(connect_info))
        .await
        .map(|entry| Json(ApiResponse::success(entry)))
        .map_err(map_sftp_error)
}

/// 重命名（同目录改名）
#[utoipa::path(
    post,
    path = "/api/ops/ssh/targets/{id}/files/rename",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    request_body = service::sftp_service::SftpRenameInput,
    params(("id" = String, Path, description = "主机 ID")),
    responses(
        (status = 200, description = "重命名后的条目", body = ApiResponse<service::sftp_service::SftpEntryView>),
        (status = 400, description = "名称非法", body = ApiError),
        (status = 404, description = "源路径不存在", body = ApiError),
        (status = 409, description = "目标已存在", body = ApiError),
    )
)]
pub async fn rename_file(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<SftpRenameInput>,
) -> Result<Json<ApiResponse<SftpEntryView>>, ApiError> {
    let id = parse_id(&id)?;
    sftp_service::rename(ctx.user_id, id, input, client_ip(connect_info))
        .await
        .map(|entry| Json(ApiResponse::success(entry)))
        .map_err(map_sftp_error)
}

/// 批量删除（单文件 / 空目录）
#[utoipa::path(
    post,
    path = "/api/ops/ssh/targets/{id}/files/delete",
    tag = "运维终端",
    security(("bearer_auth" = [])),
    request_body = service::sftp_service::SftpDeleteInput,
    params(("id" = String, Path, description = "主机 ID")),
    responses(
        (status = 200, description = "逐条删除结果", body = ApiResponse<service::sftp_service::SftpDeleteResult>),
        (status = 400, description = "路径非法 / 空列表", body = ApiError),
        (status = 409, description = "目录非空 / 未允许删目录", body = ApiError),
    )
)]
pub async fn delete_files(
    Path(id): Path<String>,
    Extension(ctx): Extension<UserContext>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(input): Json<SftpDeleteInput>,
) -> Result<Json<ApiResponse<SftpDeleteResult>>, ApiError> {
    let id = parse_id(&id)?;
    sftp_service::delete(ctx.user_id, id, input, client_ip(connect_info))
        .await
        .map(|result| Json(ApiResponse::success(result)))
        .map_err(map_sftp_error)
}
