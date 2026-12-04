//! Dynamic plugin wrapping the M5 basic rule evaluator.

m6_plugin::export_plugin!(rule_evaluator, m5_expert::BasicRuleEvaluator);
