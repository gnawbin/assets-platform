//! SCADA OPC UA 代理服务：平台后端调用 EdgeCtrl `/api/v1/opcua/*`。
//! OPC UA Server/节点树归 EdgeCtrl；平台只做代理、短时缓存、灾备备份。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use edgectrl_client::types::{
    OpcUaBrowseRequest, OpcUaMappingInput, OpcUaNodeInput, OpcUaNodeView, OpcUaTreeResponse,
};
use edgectrl_client::EdgeCtrlClient;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::scada_service;

fn cache() -> &'static DashMap<(i64, String), (Instant, OpcUaTreeResponse)> {
    static CACHE: OnceLock<DashMap<(i64, String), (Instant, OpcUaTreeResponse)>> = OnceLock::new();
    CACHE.get_or_init(DashMap::new)
}

fn ttl_secs() -> u64 {
    std::env::var("SCADA_OPCUA_TREE_CACHE_TTL_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8)
}

fn invalidate_tree_cache(edge_id: i64) {
    cache().retain(|(eid, _), _| *eid != edge_id);
}

async fn client_for_edge(edge_id: i64) -> Result<EdgeCtrlClient, String> {
    let edge = scada_service::get_edge(edge_id).await?;
    let token = match edge.edge_token_enc.as_deref() {
        Some(enc) if !enc.is_empty() => utils::crypto::decrypt_api_key(enc)
            .map_err(|e| format!("解密 Edge token 失败: {}", e))?,
        _ => String::new(),
    };
    EdgeCtrlClient::new(edge.base_url.clone(), token, Duration::from_secs(15))
        .map_err(|e| format!("构造 EdgeCtrl 客户端失败: {}", e))
}

pub async fn get_tree(
    edge_id: i64,
    parent_id: Option<&str>,
    depth: Option<i32>,
    refresh: bool,
) -> Result<OpcUaTreeResponse, String> {
    let key = format!("{}:{}", parent_id.unwrap_or(""), depth.map(|d| d.to_string()).unwrap_or_default());
    let ttl = Duration::from_secs(ttl_secs());
    if !refresh {
        if let Some(entry) = cache().get(&(edge_id, key.clone())) {
            if entry.0.elapsed() < ttl {
                return Ok(entry.1.clone());
            }
        }
    }
    let client = client_for_edge(edge_id).await?;
    let tree = client
        .opcua_tree(parent_id, depth)
        .await
        .map_err(|e| format!("获取 OPC UA 树失败: {}", e))?;
    cache().insert((edge_id, key), (Instant::now(), tree.clone()));
    Ok(tree)
}

pub async fn create_node(edge_id: i64, input: &OpcUaNodeInput) -> Result<OpcUaNodeView, String> {
    let client = client_for_edge(edge_id).await?;
    let node = client
        .create_opcua_node(input, None)
        .await
        .map_err(|e| format!("创建 OPC UA 节点失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(node)
}

pub async fn update_node(
    edge_id: i64,
    node_id: &str,
    input: &OpcUaNodeInput,
) -> Result<OpcUaNodeView, String> {
    let client = client_for_edge(edge_id).await?;
    let node = client
        .update_opcua_node(node_id, input, None)
        .await
        .map_err(|e| format!("更新 OPC UA 节点失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(node)
}

pub async fn delete_node(edge_id: i64, node_id: &str) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    let result = client
        .delete_opcua_node(node_id, None)
        .await
        .map_err(|e| format!("删除 OPC UA 节点失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(result)
}

pub async fn list_mappings(
    edge_id: i64,
    node_id: Option<&str>,
    point_external_id: Option<&str>,
) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    client
        .list_opcua_mappings(node_id, point_external_id)
        .await
        .map_err(|e| format!("查询 OPC UA 映射失败: {}", e))
}

pub async fn create_mapping(edge_id: i64, input: &OpcUaMappingInput) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    let result = client
        .create_opcua_mapping(input, None)
        .await
        .map_err(|e| format!("创建 OPC UA 映射失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(result)
}

pub async fn update_mapping(
    edge_id: i64,
    mapping_id: &str,
    input: &OpcUaMappingInput,
) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    let result = client
        .update_opcua_mapping(mapping_id, input, None)
        .await
        .map_err(|e| format!("更新 OPC UA 映射失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(result)
}

pub async fn delete_mapping(edge_id: i64, mapping_id: &str) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    let result = client
        .delete_opcua_mapping(mapping_id, None)
        .await
        .map_err(|e| format!("删除 OPC UA 映射失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(result)
}

pub async fn browse_remote(edge_id: i64, req: &OpcUaBrowseRequest) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    client
        .browse_remote(req)
        .await
        .map_err(|e| format!("远程 OPC UA 浏览失败: {}", e))
}

/// 调用 EdgeCtrl export，并把树快照保存到平台 `scada_edge_opcua_backup`（灾备恢复）。
pub async fn export_backup(edge_id: i64, operator: Option<i64>) -> Result<Value, String> {
    let _ = scada_service::get_edge(edge_id).await?;
    let client = client_for_edge(edge_id).await?;
    let tree = client
        .opcua_export()
        .await
        .map_err(|e| format!("导出 OPC UA 树失败: {}", e))?;
    let mut hasher = Sha256::new();
    hasher.update(tree.to_string().as_bytes());
    let checksum = format!("sha256:{}", hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect::<String>());
    let pool = database::get_write_pool().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let prefix = database::schema_prefix();
    let id = utils::snowflake::next_id() as i64;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO {}scada_edge_opcua_backup (id, edge_id, backup_checksum, tree_json, exported_at) VALUES ($1,$2,$3,$4,NOW())",
        prefix
    )))
    .bind(id)
    .bind(edge_id)
    .bind(&checksum)
    .bind(&tree)
    .execute(&pool)
    .await
    .map_err(|e| format!("保存 OPC UA 备份失败: {}", e))?;
    let _ = operator;
    Ok(json!({ "backup_id": id.to_string(), "checksum": checksum }))
}

pub async fn import_tree(edge_id: i64, tree: Value) -> Result<Value, String> {
    let client = client_for_edge(edge_id).await?;
    let result = client
        .opcua_import(tree, None)
        .await
        .map_err(|e| format!("导入 OPC UA 树失败: {}", e))?;
    invalidate_tree_cache(edge_id);
    Ok(result)
}