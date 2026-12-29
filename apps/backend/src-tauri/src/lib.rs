mod commands;

use std::sync::Arc;
use tauri::Manager;

/// 加载 .env TOML 配置文件，将值设置为环境变量
///
/// 解析规则已抽取到 `crates/bootstrap`（桌面与无头服务共用同一实现），
/// 这里只声明桌面形态的候选路径：
/// 1. 当前工作目录（可能是项目根目录或 src-tauri 目录）
/// 2. `src-tauri/.env.toml`（相对于当前工作目录）
/// 3. 项目根目录（通过 `CARGO_MANIFEST_DIR` 定位，即 `apps/backend/`）
fn load_env() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let root_dir = manifest_dir.parent().unwrap_or(manifest_dir);

    bootstrap::config::load_env_toml(&[
        std::path::PathBuf::from(".env.toml"),
        std::path::PathBuf::from("src-tauri/.env.toml"),
        root_dir.join(".env.toml"),
    ]);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 必须在任何 TLS 使用之前安装进程级 rustls provider（reqwest / tonic / sqlx 共用）；
    // 桌面入口 main.rs 直接调用本函数，因此这里覆盖桌面与 mobile entry。
    utils::tls::install_rustls_crypto_provider();

    // 应用启动时加载 .env 环境变量
    load_env();

    // 初始化 tracing 日志系统
    if let Err(e) = utils::logging::init_tracing() {
        eprintln!("日志系统初始化失败: {}", e);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(commands::skill_commands::SkillRegistryState(Arc::new(
            tokio::sync::Mutex::new(engine::skill_registry::SkillRegistry::new()),
        )))
        .setup(|app| {
            // 初始化 OpenTelemetry（需要 Tokio 运行时上下文）
            tauri::async_runtime::block_on(async {
                if let Err(e) = utils::logging::init_otel() {
                    tracing::warn!("OpenTelemetry 初始化失败: {}", e);
                }
            });

            // 数据库初始化 + 默认租户 schema（与无头服务共用 crates/bootstrap 的实现）
            // 失败只告警：桌面窗口仍要能打开，HTTP API 会因拿不到连接池而跳过启动
            tauri::async_runtime::block_on(async {
                if let Err(e) = bootstrap::init_database_and_schema().await {
                    tracing::error!("数据库初始化失败: {:?}", e);
                }
            });

            // LLM Router + 工作流运行时管理器（每租户引擎、持久化与 Agent checkpointer）
            let llm_router = tauri::async_runtime::block_on(bootstrap::init_llm_router());
            app.manage(llm_router.clone());

            // 在后台启动 HTTP API 服务（与 Tauri 共用 Tokio 运行时）
            match database::get_pool() {
                Ok(pool) => {
                    tracing::info!("准备启动 HTTP API 服务...");
                    tauri::async_runtime::spawn(bootstrap::serve_http(pool, llm_router));
                }
                Err(e) => {
                    tracing::error!("获取数据库连接池失败，无法启动 HTTP API 服务: {}", e);
                }
            }

            tracing::info!("Tauri setup 回调完成");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // 资产类别
            commands::category_commands::get_categories,
            commands::category_commands::get_categories_parents,
            commands::category_commands::insert_category,
            commands::category_commands::update_category,
            commands::category_commands::delete_category,
            // 角色权限
            commands::role_commands::insert_role,
            commands::role_commands::get_roles,
            commands::role_commands::get_role_menu_ids,
            commands::role_commands::assign_role_menus,
            commands::role_commands::delete_role,
            commands::role_commands::get_all_menus_tree,
            commands::role_commands::get_user_menus,
            commands::role_commands::get_user_role_ids,
            commands::role_commands::assign_user_roles,
            // 用户管理
            commands::user_commands::login,
            commands::user_commands::get_users,
            commands::user_commands::insert_user,
            commands::user_commands::update_user,
            commands::user_commands::delete_user,
            commands::user_commands::get_current_user,
            commands::user_commands::reset_password,
            // 租户管理
            commands::tenant_commands::get_tenants,
            commands::tenant_commands::insert_tenant,
            commands::tenant_commands::update_tenant,
            commands::tenant_commands::delete_tenant,
            commands::tenant_commands::switch_tenant,
            commands::tenant_commands::assign_user_tenants,
            commands::tenant_commands::get_user_tenants,
            // 注册申请
            commands::register_commands::register,
            commands::register_commands::get_registrations,
            commands::register_commands::approve_registration,
            commands::register_commands::reject_registration,
            // 部门管理
            commands::department_commands::get_departments,
            commands::department_commands::insert_department,
            commands::department_commands::update_department,
            commands::department_commands::delete_department,
            // 固定资产
            commands::asset_commands::get_hardware_assets,
            commands::asset_commands::insert_hardware_asset,
            commands::asset_commands::update_hardware_asset,
            commands::asset_commands::delete_hardware_asset,
            // 无形资产
            commands::asset_commands::get_intangible_assets,
            commands::asset_commands::insert_intangible_asset,
            commands::asset_commands::update_intangible_asset,
            commands::asset_commands::delete_intangible_asset,
            // 流程管理-领用
            commands::process_commands::get_receives,
            commands::process_commands::insert_receive,
            commands::process_commands::update_receive,
            commands::process_commands::delete_receive,
            // 流程管理-归还
            commands::process_commands::get_returns,
            commands::process_commands::insert_return,
            commands::process_commands::update_return,
            commands::process_commands::delete_return,
            // 流程管理-调拨
            commands::process_commands::get_transfers,
            commands::process_commands::insert_transfer,
            commands::process_commands::update_transfer,
            commands::process_commands::delete_transfer,
            // 流程管理-维修
            commands::process_commands::get_repairs,
            commands::process_commands::insert_repair,
            commands::process_commands::update_repair,
            commands::process_commands::delete_repair,
            // 流程管理-报废
            commands::process_commands::get_scraps,
            commands::process_commands::insert_scrap,
            commands::process_commands::update_scrap,
            commands::process_commands::delete_scrap,
            // 流程管理-采购
            commands::process_commands::get_purchases,
            commands::process_commands::insert_purchase,
            commands::process_commands::update_purchase,
            commands::process_commands::delete_purchase,
            // 知识资产（OKF 新表）
            commands::knowledge_asset_commands::get_knowledge_asset_by_tree_node,
            commands::knowledge_asset_commands::get_knowledge_asset,
            commands::knowledge_asset_commands::list_knowledge_assets,
            commands::knowledge_asset_commands::create_knowledge_asset,
            commands::knowledge_asset_commands::update_knowledge_asset,
            commands::knowledge_asset_commands::delete_knowledge_asset,
            commands::knowledge_asset_commands::attach_file_to_knowledge,
            // 知识库
            commands::knowledge_commands::get_knowledge_tree,
            commands::knowledge_commands::insert_knowledge_node,
            commands::knowledge_commands::update_knowledge_node,
            commands::knowledge_commands::delete_knowledge_node,
            commands::knowledge_commands::move_knowledge_node,
            commands::knowledge_commands::get_knowledge_list,
            commands::knowledge_commands::get_knowledge_by_id,
            commands::knowledge_commands::insert_knowledge,
            commands::knowledge_commands::update_knowledge,
            commands::knowledge_commands::delete_knowledge,
            // 知识库模块 - RAG
            commands::rag_commands::chunk_and_vectorize,
            commands::rag_commands::test_rag_retrieval,
            // 知识库模块 - 对话
            commands::conversation_commands::create_conversation,
            commands::conversation_commands::send_message,
            commands::conversation_commands::get_conversations,
            commands::conversation_commands::get_conversation_messages,
            commands::conversation_commands::update_conversation_title,
            commands::conversation_commands::delete_conversation,
            // 知识库模块 - LLM厂商
            commands::llm_provider_commands::get_llm_providers,
            commands::llm_provider_commands::get_llm_provider,
            commands::llm_provider_commands::create_llm_provider,
            commands::llm_provider_commands::update_llm_provider,
            commands::llm_provider_commands::delete_llm_provider,
            commands::llm_provider_commands::get_llm_models,
            commands::llm_provider_commands::create_llm_model,
            commands::llm_provider_commands::update_llm_model,
            commands::llm_provider_commands::delete_llm_model,
            commands::llm_provider_commands::fetch_llm_models,
            commands::llm_provider_commands::get_user_llm_setting,
            commands::llm_provider_commands::save_user_llm_setting,
            // Zen Engine - Skill 管理
            commands::skill_commands::list_skills,
            commands::skill_commands::get_skill,
            commands::skill_commands::execute_skill,
            commands::skill_commands::register_custom_skill,
            commands::skill_commands::unregister_skill,
            commands::skill_commands::get_skill_count,
            // 编号规则
            commands::numbering_commands::get_numbering_rules,
            commands::numbering_commands::get_numbering_rule,
            commands::numbering_commands::save_numbering_rule,
            commands::numbering_commands::reset_numbering_sequence,
            // 大文件上传（两步提交）
            commands::upload_commands::upload_init,
            commands::upload_commands::upload_start,
            commands::upload_commands::upload_report_chunk,
            commands::upload_commands::upload_complete,
            commands::upload_commands::upload_abort,
            commands::upload_commands::upload_get_progress,
            commands::upload_commands::upload_commit,
            commands::upload_commands::upload_get_version_history,
            // AI 工作流（bpmninja 引擎）
            commands::workflow_commands::list_workflows,
            commands::workflow_commands::get_workflow,
            commands::workflow_commands::save_workflow,
            commands::workflow_commands::delete_workflow,
            commands::workflow_commands::execute_workflow,
            commands::workflow_commands::list_executions,
            commands::workflow_commands::get_execution,
            commands::workflow_commands::cancel_execution,
            commands::workflow_commands::list_pending_tasks,
            commands::workflow_commands::complete_user_task,
            // 运维采集（Docker / Swarm / K8s，只读）
            commands::ops_commands::get_ops_providers,
            commands::ops_commands::get_ops_connections,
            commands::ops_commands::get_ops_connection,
            commands::ops_commands::create_ops_connection,
            commands::ops_commands::update_ops_connection,
            commands::ops_commands::delete_ops_connection,
            commands::ops_commands::test_ops_connection_draft,
            commands::ops_commands::test_ops_connection,
            commands::ops_commands::collect_ops_resources,
            commands::ops_commands::get_ops_links,
            commands::ops_commands::bind_ops_link,
            commands::ops_commands::get_ops_container_logs,
            commands::ops_commands::get_ops_container_stats,
            commands::ops_commands::get_ops_pod_logs,
            commands::ops_commands::get_ops_pod_metrics,
            commands::ops_commands::open_ops_terminal_session,
            commands::ops_commands::close_ops_terminal_session,
            // AI Agent 沙箱（CubeSandbox；SANDBOX_ENABLED=false 时统一返回错误）
            commands::sandbox_commands::sandbox_health,
            commands::sandbox_commands::sandbox_session,
            commands::sandbox_commands::sandbox_exec_code,
            commands::sandbox_commands::sandbox_run_command,
            commands::sandbox_commands::sandbox_upload_file,
            commands::sandbox_commands::sandbox_read_file,
            commands::sandbox_commands::sandbox_list_files,
            commands::sandbox_commands::sandbox_pause_session,
            commands::sandbox_commands::sandbox_resume_session,
            commands::sandbox_commands::sandbox_release_session,
        ])
        .build(tauri::generate_context!())
        .map(|app| {
            app.run(|_app_handle, event| {
                // 桌面形态退出时关闭托管的本机 MCP 子进程（kill_on_drop(false)，
                // 不主动停止会在退出后残留）；`stop_all` 幂等，收到多次事件无副作用。
                if matches!(
                    event,
                    tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
                ) {
                    tauri::async_runtime::block_on(service::mcp_service::shutdown_runtime());
                }
            });
        })
        .unwrap_or_else(|e| {
            tracing::error!("Tauri 应用运行出错: {}", e);
        });
}

#[cfg(test)]
mod tests {
    // 集成测试在 tests/ 目录中
}
