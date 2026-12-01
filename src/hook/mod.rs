pub(crate) mod dispatch;
pub(crate) mod event;
pub(crate) mod install;
pub(crate) mod response;

pub(crate) fn norm_cmp_path(p: &std::path::Path) -> String {
    crate::fs::norm_cmp_path(p)
}

#[cfg(test)]
pub(crate) static HOOK_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
