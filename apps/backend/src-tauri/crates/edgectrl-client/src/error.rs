use thiserror::Error;

/// EdgeCtrl 客户端错误（HTTP 传输 / 业务错误 envelope / 解析失败）
#[derive(Debug, Error)]
pub enum EdgeCtrlError {
    #[error("EdgeCtrl 传输失败: {0}")]
    Transport(String),
    #[error("EdgeCtrl 响应解析失败: {0}")]
    Decode(String),
    #[error("EdgeCtrl 接口错误: status={status}, code={code}, message={message}")]
    Api {
        status: u16,
        code: i64,
        message: String,
        request_id: Option<String>,
    },
    #[error("非法输入: {0}")]
    InvalidInput(String),
}

impl EdgeCtrlError {
    /// 面向平台 API 的 HTTP 状态建议
    pub fn suggested_http_status(&self) -> u16 {
        match self {
            EdgeCtrlError::Api { status, .. } => match *status {
                400 => 400,
                401 | 403 => 502,
                404 => 404,
                409 => 409,
                422 => 422,
                429 => 503,
                _ => 502,
            },
            EdgeCtrlError::InvalidInput(_) => 400,
            EdgeCtrlError::Transport(_) | EdgeCtrlError::Decode(_) => 503,
        }
    }
}