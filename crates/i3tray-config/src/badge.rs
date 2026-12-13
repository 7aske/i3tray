use serde::Deserialize;

use crate::ConfigError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BadgeMetric {
    #[default]
    AttentionCount,
    IconCount,
    NotificationSum,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Badge {
    pub metric: BadgeMetric,
    pub show_zero: bool,
}

impl Default for Badge {
    fn default() -> Self {
        Self {
            metric: BadgeMetric::AttentionCount,
            show_zero: false,
        }
    }
}

impl Badge {
    pub fn validate(&self) -> Result<(), ConfigError> {
        Ok(())
    }

    pub fn value(
        &self,
        icon_count: u32,
        attention_count: u32,
        notification_sum: u32,
    ) -> u32 {
        match self.metric {
            BadgeMetric::AttentionCount => attention_count,
            BadgeMetric::IconCount => icon_count,
            BadgeMetric::NotificationSum => notification_sum,
        }
    }

    pub fn metric_name(&self) -> &'static str {
        match self.metric {
            BadgeMetric::AttentionCount => "attention_count",
            BadgeMetric::IconCount => "icon_count",
            BadgeMetric::NotificationSum => "notification_sum",
        }
    }
}
