//! Prowlarr's notifications: the same connections as the other
//! personalities' (Discord, the webhook...), with Prowlarr's events
//! (grab, health issue and restored, application update).

use chrono::{DateTime, Utc};

use crate::model::Provider;
use crate::notifications::{NotificationDefinition, Notifier, TestOutcome};
use crate::validation::ValidationFailure;

/// `definition.Settings.Validate()`: the connection's own validator.
pub fn validate(p: &Provider) -> Vec<ValidationFailure> {
    NotificationDefinition::from_provider(p).validate_settings()
}

/// `_notificationFactory.Test(definition)`.
pub async fn test(notifier: &Notifier, p: &Provider, now: DateTime<Utc>) -> TestOutcome {
    notifier
        .test(&NotificationDefinition::from_provider(p), now)
        .await
}
