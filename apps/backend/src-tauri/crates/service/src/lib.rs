pub mod assets_categories_service;
pub mod assets_service;
pub mod api_key_service;
pub mod container_exec_service;
pub mod container_probe_service;
pub mod conversation_service;
pub mod department_service;
// 视频关键帧 → VLM 语义描述（task-queue worker 消费 ParseResult.images 时调用）
pub mod frame_describer;
pub mod knowledge_asset_service;
pub mod knowledge_service;
pub mod llm_factory;
pub mod llm_gateway_service;
// LLM 调用计量（沙箱内 Agent 经内部端点调用模型网关）
pub mod llm_call_record;
pub mod llm_provider_service;
// MCP 资产治理：服务注册 / 变量 / 测试 / 发现 / 执行审计（P1）
pub mod mcp_service;
pub mod numbering_service;
pub mod oauth_service;
pub mod ops_service;
// SCADA 组态模块基础数据（通道/设备/点位/边缘节点）
pub mod scada_service;
// SCADA ↔ EdgeCtrl 配置同步（快照/apply/同步日志）
pub mod scada_edge_sync;
// SCADA 运行时缓存（PointCache）与 ingest 推送接收
pub mod scada_runtime;
pub mod scada_ingest_service;
// SCADA OPC UA 代理（调用 EdgeCtrl /api/v1/opcua/*）
pub mod scada_opcua_proxy_service;
// SCADA 编排 v1：定义/发布/版本/回滚/执行镜像
pub mod scada_orchestration_service;
// SCADA 反向控制：四道闸门 + points/write 代理 + 审计
pub mod scada_control_service;
// SCADA 告警查询（scada_edge_alarm）
pub mod scada_alarm_service;
// SCADA 心跳超时离线判定后台任务
pub mod scada_health_service;
// SCADA 后台维护清理（保留期）
pub mod scada_maintenance_service;
pub mod process_service;
pub mod rag_service;
pub mod register_service;
// 混合路由检索：RAGRetriever 门面的内核（设计文档 docs/知识库模块/混合路由（Hybrid Routing）架构设计方案.md）
pub mod retrieval;
pub mod role_service;
pub mod sandbox_service;
// OCSF 安全事件 → public.sys_oper_log（上游文档 §6.8 通道 2）
pub mod sandbox_audit;
pub mod session_service;
// SSH 终端：主机配置 CRUD + 指纹探测 + 会话 hub + 空闲回收
pub mod ssh_service;
// SSH 主机监控：内存 / 磁盘 / 系统 / 进程采集 + 历史趋势（只读）
pub mod ssh_monitor_service;
// SFTP 文件传输：浏览 / 上传 / 下载 / 新建 / 重命名 / 删除 + 操作审计
pub mod sftp_service;
// 图形远程桌面（VNC / RDP）：目标 CRUD + 探活 + 会话 hub + 审计（字节泵在 api 层）
pub mod desktop_service;
// 图形远程桌面：RDP 拓扑 B 的 Devolutions Gateway 关联令牌签发（§9.3.3）
pub mod desktop_gateway;
pub mod tenant_service;
pub mod user_service;

#[cfg(test)]
mod tls_provider_tests {
    /// 复现 `Could not automatically determine the process-level CryptoProvider`。
    ///
    /// 本 crate 同时依赖 `utils` 与 `reqwest`，是运行时**第一次构造 reqwest Client**
    /// 的真实路径（LLM 调用 / 文档解析）；安装 provider 后构造必须成功。
    #[test]
    fn reqwest_client_builds_after_provider_install() {
        utils::tls::install_rustls_crypto_provider();
        reqwest::Client::builder()
            .build()
            .expect("安装 ring provider 后 reqwest Client 构造不应失败");
    }
}
