# MCP 资产治理模块

> 统一菜单入口：MCP 服务、MCP 队列
> 设计文档：[MCP资产化治理平台设计方案.md](./MCP资产化治理平台设计方案.md)

---

## 菜单结构

```mermaid
graph TB
    MCP["🧩 MCP 治理\n/mcp"] --> SVC["📦 MCP 服务\n/mcp"]
    MCP --> QUEUE["⏳ MCP 队列\n/mcp/queue"]
    SVC --> NEW["➕ 新建（手动 / 生成器）\n/mcp/new"]
    SVC --> DETAIL["🔍 服务详情\n/mcp/{id}"]
    DETAIL --> TOOLS["🛠 工具清单 / 执行"]
    DETAIL --> VERS["🗂 版本 / 回滚"]
    DETAIL --> LOGS["📜 启动日志"]
    style MCP fill:#e1f5fe,stroke:#01579b
    style SVC fill:#e3f2fd,stroke:#1565c0
    style QUEUE fill:#fff3e0,stroke:#e65100
```

| 菜单项                  | 路径                     | 按钮权限点         | 状态                 |
| ----------------------- | ------------------------ | ------------------ | -------------------- |
| 🧩 **MCP 治理**（目录） | –                        | –                  | P0 种子（P1 起可见） |
| 📦 **MCP 服务**         | `/mcp`                   | `mcp:service:list` | ✅ P1 已完成         |
| 🔍 **服务详情**         | `/mcp/detail?serviceId=` | `mcp:service:list` | ✅ P1 已完成         |
| ⏳ **MCP 队列**         | `/mcp/queue`             | `mcp:task:list`    | ✅ P3 已完成         |

---

## 文档索引

| 文档                                                           | 说明                                                                     |
| -------------------------------------------------------------- | ------------------------------------------------------------------------ |
| [MCP资产化治理平台设计方案.md](./MCP资产化治理平台设计方案.md) | 四层管理模型（注册 / 发现 / 运行 / 版本）+ 生成队列 + 三道校验的完整设计 |

---

## 数据表清单（全部在租户 schema）

| 表名                             | 所属层        | 说明                                                         |
| -------------------------------- | ------------- | ------------------------------------------------------------ |
| `mcp_service`                    | LAYER 01 / 03 | 服务注册：名称、连接方式、端口、启动命令、默认版本、运行状态 |
| `mcp_service_var`                | LAYER 01      | 服务变量（AES-GCM 密文），改动需重启                         |
| `mcp_tool`                       | LAYER 02      | `tools/list` 回写的工具名 / 描述 / 参数 schema               |
| `mcp_version`                    | LAYER 04      | 版本记录 + OSS 目录 + 文件清单                               |
| `mcp_runtime_session`            | LAYER 03      | 启动 / 停止留痕：PID、端口、脱敏日志、退出码                 |
| `mcp_tool_call`                  | 审计          | 工具执行记录：脱敏入参、耗时、错误、结果摘要                 |
| `task_ticket`（增量列 `ref_id`） | 生成队列      | 复用任务中心票据，`task_type='mcp_generate'`                 |

---

## 关键文件索引（实施后）

| 路径                                                                      | 说明                                          | 阶段     |
| ------------------------------------------------------------------------- | --------------------------------------------- | -------- |
| `apps/backend/src-tauri/crates/mcp/`                                      | 契约 + JSON-RPC 客户端 + 规范/校验 + 进程托管 | P0/P1/P2 |
| `apps/backend/src-tauri/crates/service/src/mcp_service.rs`                | 业务编排（CRUD / 测试 / 发现 / 执行 / 回滚）  | P1/P2    |
| `apps/backend/src-tauri/crates/api/src/mcp_routes.rs`                     | HTTP 路由（认证 + authz）                     | P1       |
| `apps/backend/src-tauri/crates/task-queue/src/job.rs`                     | `McpGenerateTask` 契约                        | P3       |
| `apps/backend/src-tauri/crates/database/src/sql/mcp_module_migration.sql` | 租户表 DDL                                    | P0       |
| `apps/web/src/services/mcpService.ts`                                     | 前端命令封装                                  | P1       |
| `apps/web/src/app/mcp/`                                                   | 列表 / 新建 / 队列 / 详情                     | P1/P3    |

---

_文档结束_
