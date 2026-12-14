pub mod assets_categories_service;
pub mod assets_service;
pub mod api_key_service;
pub mod container_exec_service;
pub mod container_probe_service;
pub mod conversation_service;
pub mod department_service;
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
