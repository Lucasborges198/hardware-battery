use crate::{
    domain::config::AppConfig,
    ports::{AutostartPort, ConfigStorePort, PortError},
};
pub fn save_settings<S: ConfigStorePort, A: AutostartPort>(
    draft: AppConfig,
    store: &mut S,
    autostart: &mut A,
) -> Result<AppConfig, PortError> {
    draft.validate().map_err(|_| PortError {
        kind: crate::ports::PortErrorKind::InvalidFrame,
        operation: "validate settings",
        retryable: false,
    })?;
    let prior = autostart.status()?;
    if prior != draft.autostart {
        autostart.set_enabled(draft.autostart)?;
    }
    if let Err(e) = store.save(&draft) {
        if prior != draft.autostart {
            let _ = autostart.set_enabled(prior);
        }
        return Err(e);
    }
    Ok(draft)
}

pub fn resolve_settings<S: ConfigStorePort, A: AutostartPort>(
    draft: Option<AppConfig>,
    store: &mut S,
    autostart: &mut A,
) -> Result<Option<AppConfig>, PortError> {
    draft
        .map(|cfg| save_settings(cfg, store, autostart))
        .transpose()
}
