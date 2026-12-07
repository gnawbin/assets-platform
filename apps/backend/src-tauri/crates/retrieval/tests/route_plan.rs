//! 路由计划：决策表顺序、确定性、`plan_hash` 语义。
//!
//! ```bash
//! cargo test -p retrieval --test route_plan
//! ```

use retrieval::{
    Budget, Intent, LaneKind, QueryFilters, RetrievalPolicy, RouteEngine, RouteMode, RouteReason,
    RouteSignal, SeedSource, plan_hash,
};

fn enabled_policy() -> RetrievalPolicy {
    RetrievalPolicy {
        enabled: true,
        ..RetrievalPolicy::default()
    }
}

fn signal(intent: Intent, anchors: Vec<i64>) -> RouteSignal {
    RouteSignal {
        intent,
        anchors,
        modality: Vec::new(),
        time_window: None,
        filters: QueryFilters::default(),
        budget: Budget::default(),
        graph_nodes: 100,
        graph_edges: 500,
        latency_budget_ms: 800,
        top_k: 5,
    }
}

#[test]
fn disabled_plan_is_vector_only() {
    let engine = RouteEngine::new(RetrievalPolicy::default()).expect("默认配置必须合法");
    let plan = engine.plan(&signal(Intent::Relational, vec![1, 2]));

    assert_eq!(plan.mode, RouteMode::Vector);
    assert_eq!(plan.lanes.len(), 1, "关闭时只有向量通道");
    assert_eq!(plan.lanes[0].kind, LaneKind::Vector);
    assert_eq!(plan.lanes[0].top_k, 20, "top_k 5 × 过采样 4");
    assert_eq!(plan.lanes[0].oversample, 4);
    assert!(plan.trust.is_none(), "单通道不做信任加成");
    assert!(plan.reasons.contains(&RouteReason::RouteDisabled));
    assert!(!plan.has_graph_lane());
}

#[test]
fn plan_is_deterministic_over_1000_runs() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let sig = signal(Intent::Relational, vec![3, 1, 3, 2]);
    let first = serde_json::to_string(&engine.plan(&sig)).expect("可序列化");
    for _ in 0..1000 {
        let again = serde_json::to_string(&engine.plan(&sig)).expect("可序列化");
        assert_eq!(again, first, "同输入必须逐字节一致");
    }
}

#[test]
fn relational_with_anchors_opens_graph_lane() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let plan = engine.plan(&signal(Intent::Relational, vec![7]));

    assert_eq!(plan.mode, RouteMode::Hybrid);
    assert_eq!(plan.lanes.len(), 2);
    let graph = plan.lane(LaneKind::Graph).expect("必须有图通道");
    assert_eq!(graph.seed_from, SeedSource::Anchors);
    assert!((graph.weight - 0.6).abs() < f32::EPSILON);
    assert_eq!(graph.depth, 1);
    assert_eq!(graph.top_k, 10);
    let trust = plan.trust.expect("Hybrid 必须带信任参数");
    assert!((trust.lambda - 0.2).abs() < f32::EPSILON);
    assert!(plan.reasons.contains(&RouteReason::IntentRelational));
    assert!(
        plan.reasons
            .contains(&RouteReason::AnchorsFound { count: 1 })
    );
}

#[test]
fn relational_without_anchors_seeds_from_vector() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let plan = engine.plan(&signal(Intent::Relational, Vec::new()));

    assert_eq!(plan.mode, RouteMode::Hybrid);
    assert_eq!(
        plan.lane(LaneKind::Graph).expect("图通道").seed_from,
        SeedSource::VectorTopN
    );
    assert!(plan.reasons.contains(&RouteReason::NoAnchorsSeedFromVector));
}

#[test]
fn cold_start_keeps_single_lane() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let mut sig = signal(Intent::Relational, vec![7]);
    sig.graph_nodes = 5;
    let plan = engine.plan(&sig);

    assert_eq!(plan.mode, RouteMode::Vector);
    assert!(
        plan.reasons
            .contains(&RouteReason::GraphColdStart { nodes: 5 })
    );
}

#[test]
fn budget_guard_keeps_single_lane() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let mut sig = signal(Intent::Relational, vec![7]);
    sig.latency_budget_ms = 50;
    let plan = engine.plan(&sig);

    assert_eq!(plan.mode, RouteMode::Vector);
    assert!(plan.reasons.contains(&RouteReason::BudgetGuard));
}

#[test]
fn descriptive_intent_never_opens_graph() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let plan = engine.plan(&signal(Intent::Descriptive, vec![7]));

    assert_eq!(plan.mode, RouteMode::Vector);
    assert!(plan.reasons.contains(&RouteReason::IntentDescriptive));
    assert!(!plan.has_graph_lane());
}

#[test]
fn explicit_graph_mode_uses_max_depth() {
    let policy = RetrievalPolicy {
        enabled: true,
        default_mode: "graph".to_string(),
        ..RetrievalPolicy::default()
    };
    let engine = RouteEngine::new(policy).expect("配置合法");
    let plan = engine.plan(&signal(Intent::Descriptive, Vec::new()));

    assert_eq!(plan.mode, RouteMode::Graph);
    assert_eq!(plan.lanes.len(), 1);
    assert_eq!(plan.lanes[0].kind, LaneKind::Graph);
    assert_eq!(plan.lanes[0].depth, retrieval::MAX_GRAPH_DEPTH);
    assert!(
        plan.reasons
            .contains(&RouteReason::ExplicitMode(RouteMode::Graph))
    );
}

#[test]
fn modality_words_push_filters_down() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let mut sig = signal(Intent::Neutral, Vec::new());
    sig.modality = vec!["image".to_string()];
    let plan = engine.plan(&sig);

    assert_eq!(plan.filters.source_types, vec!["image".to_string()]);
    assert!(plan.reasons.contains(&RouteReason::ModalityFilter {
        kinds: vec!["image".to_string()],
    }));
}

#[test]
fn plan_hash_ignores_reasons_but_tracks_core_fields() {
    let engine = RouteEngine::new(enabled_policy()).expect("配置合法");
    let plan = engine.plan(&signal(Intent::Relational, vec![7]));
    let base = plan_hash(&plan);

    let mut without_reasons = plan.clone();
    without_reasons.reasons.clear();
    assert_eq!(
        plan_hash(&without_reasons),
        base,
        "reasons 不进哈希（改解释文案不应让缓存全失效）"
    );

    let mut version_bumped = plan.clone();
    version_bumped.policy_version = "v2".to_string();
    assert_ne!(
        plan_hash(&version_bumped),
        base,
        "policy_version 必须进哈希"
    );

    let mut weight_changed = plan.clone();
    for lane in &mut weight_changed.lanes {
        if lane.kind == LaneKind::Graph {
            lane.weight = 0.8;
        }
    }
    assert_ne!(plan_hash(&weight_changed), base, "权重必须进哈希");

    let mut budget_changed = plan;
    budget_changed.budget.max_items = 1;
    assert_ne!(plan_hash(&budget_changed), base, "预算必须进哈希");

    assert_eq!(base.len(), 16, "FNV-1a 64 输出 16 个十六进制字符");
}

#[test]
fn request_override_beats_policy_default_mode() {
    let policy = RetrievalPolicy {
        enabled: true,
        default_mode: "graph".to_string(),
        ..RetrievalPolicy::default()
    };
    let engine = RouteEngine::new(policy).expect("配置合法");
    let sig = signal(Intent::Relational, vec![7]);

    let policy_plan = engine.plan(&sig);
    assert_eq!(
        policy_plan.mode,
        RouteMode::Graph,
        "配置的显式模式优先于意图判定"
    );

    let forced = engine.plan_with_override(&sig, Some(RouteMode::Vector));
    assert_eq!(forced.mode, RouteMode::Vector, "请求级覆写优先于配置");
    assert_eq!(forced.lanes.len(), 1);
    assert_eq!(forced.lanes[0].kind, LaneKind::Vector);
    assert!(
        forced
            .reasons
            .contains(&RouteReason::ExplicitMode(RouteMode::Vector)),
        "覆写必须留下 ExplicitMode 归因"
    );
    assert_ne!(
        plan_hash(&forced),
        plan_hash(&policy_plan),
        "覆写改变计划 → 缓存 key 必须随之变化"
    );

    let hybrid = engine.plan_with_override(&sig, Some(RouteMode::Hybrid));
    assert_eq!(hybrid.mode, RouteMode::Hybrid);
    assert_eq!(hybrid.lanes.len(), 2);
    assert!(hybrid.has_graph_lane());
}

#[test]
fn request_override_is_ignored_while_switch_is_off() {
    let engine = RouteEngine::new(RetrievalPolicy::default()).expect("默认配置合法");
    let sig = signal(Intent::Relational, vec![7]);
    let plan = engine.plan_with_override(&sig, Some(RouteMode::Hybrid));

    assert_eq!(plan.mode, RouteMode::Vector, "总开关关闭时覆写不得生效");
    assert!(plan.reasons.contains(&RouteReason::RouteDisabled));
    assert!(
        !plan
            .reasons
            .contains(&RouteReason::ExplicitMode(RouteMode::Hybrid)),
        "关闭态不应出现显式模式归因"
    );
}

#[test]
fn invalid_policy_is_rejected_at_construction() {
    let bad = RetrievalPolicy {
        rrf_k: 0,
        ..enabled_policy()
    };
    assert!(RouteEngine::new(bad).is_err());

    let bad = RetrievalPolicy {
        graph_depth: 3,
        ..enabled_policy()
    };
    assert!(RouteEngine::new(bad).is_err());

    let bad = RetrievalPolicy {
        fusion: "linear".to_string(),
        ..enabled_policy()
    };
    assert!(
        RouteEngine::new(bad).is_err(),
        "linear 本期未实现，必须拒绝"
    );
}
