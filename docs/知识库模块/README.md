# 知识库模块

> 统一菜单入口：知识库、智能问答、LLM厂商配置

---

## 菜单结构

```mermaid
graph TB
    subgraph 侧边栏菜单
        KB["📚 知识库"]
        KB --> KM["📖 知识管理\n/knowledge-asset"]
        KB --> QA["💬 智能问答\n/chat"]
        KB --> CFG["⚙️ 系统配置"]
        CFG --> LLM["🧠 LLM厂商管理\n/settings/llm"]
        CFG --> PREF["👤 模型偏好\n/settings/llm/preference"]
    end
    
    style KB fill:#e1f5fe,stroke:#01579b
    style KM fill:#e3f2fd,stroke:#1565c0
    style QA fill:#f3e5f5,stroke:#7b1fa2
    style CFG fill:#fff3e0,stroke:#e65100
```

| 菜单项 | 路径 | order_num | 状态 | 说明 |
|--------|------|-----------|------|------|
| 📖 **知识库管理** | `/knowledge` | 1 | ✅ 已有 | 知识树 + Markdown编辑器 + 文件上传 |
| 💬 **智能问答** | `/chat` | 2 | ❌ 待建 | 多轮对话 + RAG检索 + 溯源引用 |
| ⚡ **Skill 管理** | `/skills` | 3 | ✅ 已有 | 从原 AI 工作流移入 |
| 🧠 **LLM厂商管理** | `/settings/llm` | 4 | ❌ 待建 | 厂商密钥/模型/权重管理 |
| 👤 **模型偏好** | `/settings/llm/preference` | 5 | ❌ 待建 | 用户默认模型/温度/Token配置 |

---

## 文档索引

| 文档 | 文件 | 说明 |
|------|------|------|
| 架构梳理与重新设计方案 | [知识库模块架构梳理与重新设计方案.md](./知识库模块架构梳理与重新设计方案.md) | 整体架构、数据库设计、实施路线图 |
| 多LLM厂商兼容设计 | [多LLM厂商兼容设计方案.md](./多LLM厂商兼容设计方案.md) | 适配器模式、密钥安全、负载均衡、用量统计 |
| LLM协议适配crate设计 | [LLM协议适配crate设计方案.md](./LLM协议适配crate设计方案.md) | 双协议拆分：llm 契约 + llm-openai + llm-anthropic、真流式、工具调用 |
| trustgraph-lite 信任图谱内核 | [trustgraph-lite轻量级信任图谱内核设计方案.md](./trustgraph-lite轻量级信任图谱内核设计方案.md) | 纯内存图内核、信任传播、快照导出，与 knowledge_relation 的边界 |
| 混合路由（Vector + TrustGraph-lite） | [混合路由（Hybrid Routing）架构设计方案.md](./混合路由（Hybrid%20Routing）架构设计方案.md) | 确定性路由 → 双通道召回 → RRF 融合 → 信任重排；节点映射与 DDL 增量、多模态下推、缓存 key 扩展、扁平配置、三级回滚、R0–R6 阶段 |
| trustgraph 集群消息总线（Pulsar）客户端基建 | [trustgraph集群消息总线（Pulsar）客户端基建设计方案.md](./trustgraph集群消息总线（Pulsar）客户端基建设计方案.md) | `mq` crate 契约、`pulsar 6.9.1`（rustls-ring）选型、单 crate 双 feature（memory 默认 / pulsar 可选）、信封与配置、多客户端语义（`instance` / `shared`），本轮零接线 |
| CubeSandbox 沙箱 crate 整合 | [CubeSandbox沙箱crate整合设计方案.md](./CubeSandbox沙箱crate整合设计方案.md) | 控制面 CubeAPI / 数据面 CubeProxy 拆解、沙箱生命周期与执行链路、会话亲和与降级策略 |
| OpenShell 沙箱整合可行性 | [OpenShell沙箱整合可行性分析（嵌入vs独立部署）.md](./OpenShell沙箱整合可行性分析（嵌入vs独立部署）.md) | 嵌入式 vs 独立部署辨析、集成模式 M1~M8、外部材料核验、Agent 默认沙箱内（M1b）与 OCSF 审计双通道、契约映射与部署拓扑 |
| OpenShell 沙箱 Agent 落地（Rust） | [OpenShell沙箱Agent落地设计（Rust版）.md](./OpenShell沙箱Agent落地设计（Rust版）.md) | Agent 进沙箱的 Rust 落地：`agent-core` + `agent-runner` 双 crate、step 协议 v1、内部 OpenAI 兼容 LLM 端点与计量补齐、工具分工（RAG 留平台）、B-Ⅰ/B-Ⅱ 两形态实施顺序；**默认 `in_process`（同进程、不启用沙盒）**，沙盒为配置可选 |
| RAG多轮问答设计 | [智能问答系统（RAG多轮对话）设计方案.md](./智能问答系统（RAG多轮对话）设计方案.md) | RAG检索、会话管理、溯源引用、前端交互 |
| 多模态问答设计 | [智能问答多模态（文件与视频上传）设计方案.md](./智能问答多模态（文件与视频上传）设计方案.md) | 聊天页文件/视频上传、视觉 LLM 理解、doc-parser 解析接入 |
| bpmninja 与 Camunda 8 数据/建模统一 | [bpmninja-camunda8 数据与建模统一方案.md](../bpmninja-camunda8%20数据与建模统一方案.md) | 三层统一边界（建模可统一 / 业务数据可统一 / 运行时不统一）、BPMN 方言映射、`engine_type` 数据泛化、引擎端口抽象 |

---

## 子系统关系

```mermaid
graph TB
    subgraph 知识库子系统
        KT["📁 knowledge_tree\n知识树目录"]
        KA["📄 knowledge_asset\nOKF知识资产"]
        DC["🔬 document_chunk\n向量分片 pgvector"]
    end
    
    subgraph 智能问答子系统
        CV["💬 conversation\n对话会话"]
        MSG["📝 message\n会话消息+引用"]
        MEM["🧠 memory\n长期记忆"]
    end
    
    subgraph LLM管理子系统
        LP["🏭 llm_provider\n厂商配置"]
        LM["🧠 llm_model\n模型管理"]
        US["👤 user_llm_setting\n用户偏好"]
        CR["📊 llm_call_record\n调用统计"]
    end
    
    CV -->|绑定目录| KT
    CV -->|RAG检索| DC
    MSG -->|引用| KA
    
    LP --> LM
    LM --> US
    US --> CV
    CR --> CV
    CR -.->|消耗统计| US
    
    style 知识库子系统 fill:#e1f5fe,stroke:#01579b
    style 智能问答子系统 fill:#f3e5f5,stroke:#7b1fa2
    style LLM管理子系统 fill:#fff3e0,stroke:#e65100
```

---

## 数据表清单

| 表名 | 子系统 | 状态 | 说明 |
|------|--------|------|------|
| `knowledge_tree` | 知识库 | ✅ 已有 | 树形目录，node_type扩展为 folder/raw_file/wiki_node/skill |
| `knowledge_asset` | 知识库 | ✅ 已有 | OKF七层知识分类内容主体 |
| `document_chunk` | 知识库 | ❌ 待建 | 向量分片 + pgvector + HNSW索引 |
| `conversation` | 智能问答 | ❌ 待建 | 对话会话，绑定知识树目录 |
| `message` | 智能问答 | ❌ 待建 | 消息记录，含引用资产IDs + 原文快照 |
| `memory` | 智能问答 | ❌ 待建 | 长期记忆 + 遗忘曲线复习 |
| `skill_execution` | 智能问答 | ❌ 待建 | 技能执行日志 |
| `llm_provider` | LLM管理 | ❌ 待建 | 厂商配置，AES加密密钥存储 |
| `llm_model` | LLM管理 | ❌ 待建 | 模型明细，含价格/上下文窗口 |
| `user_llm_setting` | LLM管理 | ❌ 待建 | 用户模型偏好，一对一 |
| `llm_call_record` | LLM管理 | ❌ 待建 | 全链路调用日志 + 费用统计 |
| `sys_user_profile` | 系统 | ❌ 待建 | 用户个性化配置 |
| `sys_system_config` | 系统 | ❌ 待建 | 全局参数配置驱动 |
| `sys_file_type_parse` | 系统 | ❌ 待建 | 文件OCR/ASR解析规则 |
| `sys_scheduled_task` | 系统 | ❌ 待建 | 定时任务 |
| `sys_upload_task` | 系统 | ❌ 待建 | 分片上传替代 `file_uploads` |
| `sys_oper_log` | 系统 | ❌ 待建 | 用户操作日志 |
| `sys_error_log` | 系统 | ❌ 待建 | 系统异常日志 |
| `sys_tag` | 系统 | ❌ 待建 | 全局公共标签 |

---

## 实施优先级

```mermaid
quadrantChart
    title 实施优先级矩阵
    x-axis 实现难度 -->
    y-axis 业务价值 -->
    quadrant-1 快速交付
    quadrant-2 重点项目
    quadrant-3 低优先级
    quadrant-4 攻坚项目
    document_chunk: [0.3, 0.85]
    conversation: [0.4, 0.80]
    message: [0.4, 0.80]
    llm_provider: [0.5, 0.75]
    llm_model: [0.5, 0.75]
    user_llm_setting: [0.3, 0.65]
    memory: [0.4, 0.60]
    llm_call_record: [0.4, 0.55]
    skill_execution: [0.3, 0.50]
    sys_config: [0.2, 0.70]
    sys_tag: [0.15, 0.40]
```

| 优先级 | 表 | 建议分配 |
|--------|----|---------|
| 🥇 **P0** | document_chunk, conversation, message, llm_provider, llm_model | 第一波 |
| 🥈 **P1** | user_llm_setting, sys_system_config, memory | 第二波 |
| 🥉 **P2** | llm_call_record, sys_oper_log, sys_error_log, sys_upload_task | 第三波 |
| ⏳ **P3** | skill_execution, sys_tag, sys_scheduled_task, sys_file_type_parse, sys_user_profile | 后续迭代 |

---

## 关键文件索引

| 路径 | 说明 | 行数 | 状态 |
|------|------|------|------|
| `src-tauri/src/database/models.rs` | Rust Model 定义 | 842 | ✅ 含KnowledgeAsset |
| `src-tauri/src/service/knowledge_asset_service.rs` | 知识资产 Service | 250 | ✅ |
| `src-tauri/src/commands/knowledge_asset_commands.rs` | 知识资产 Command | 147 | ✅ |
| `src-tauri/src/commands/knowledge_asset_commands.rs` | 知识资产 Command | 147 | ✅ |
| `src-tauri/src/lib.rs` (213-231) | 已注册命令 | 249 | ✅ |
| `src-tauri/src/database/sql/tenant_tables.sql` | 业务表DDL | 632 | ✅ 含新旧表 |
| `src/app/knowledge-asset/page.tsx` | 知识资产管理页面 | 736 | ✅ 主页面 |
| `src/components/MarkdownEditor/` | 编辑器组件(5文件) | - | ✅ |
| `src/services/knowledgeAssetService.ts` | 前端知识资产API | 110 | ✅ |

---

*文档结束*