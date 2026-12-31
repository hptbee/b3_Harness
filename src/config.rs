//! Unified, typed TOML configuration resolver, adaptive model router, and CLI.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    find_reparse_in_path_hierarchy, has_control_chars, has_reparse_in_path_steps,
    is_reparse_or_symlink, is_reparse_or_symlink_meta, is_unc_or_network_path, normalize_repo_root,
    resolve_unresolved_path, write_atomic_lf,
};
use crate::json::JsonValue;
use crate::toml_lite::{
    format_toml_value, parse_toml_strict, set_toml_key_preserving_comments, TomlDocument,
    TomlValue, MAX_TOML_BYTES,
};

pub const DEFAULT_CONFIG_TEMPLATE: &str = include_str!("../config/config.example.toml");

/// Enforcement mode for B3 host-native guard hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HookMode {
    #[default]
    Enforce,
    Audit,
    Off,
}

impl HookMode {
    /// Strictly parses `enforce`, `audit`, or `off`.
    pub fn parse(raw: &str) -> Result<Self, B3Error> {
        match raw.trim() {
            "enforce" => Ok(Self::Enforce),
            "audit" => Ok(Self::Audit),
            "off" => Ok(Self::Off),
            other => Err(fail(
                format!(
                    "HOOK_CONFIG_INVALID: invalid hook mode '{other}'; expected enforce, audit, or off"
                ),
                1,
            )),
        }
    }

    /// Returns the canonical lowercase string form of the mode.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enforce => "enforce",
            Self::Audit => "audit",
            Self::Off => "off",
        }
    }
}

const ROLE_NAMES: [&str; 10] = [
    "main",
    "planning",
    "implementation",
    "debugging",
    "research",
    "reviewer",
    "fixer",
    "security_reviewer",
    "architecture_reviewer",
    "performance_reviewer",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSource {
    Default,
    Personal,
    Project,
    Env,
    Invocation,
}

impl ConfigSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Personal => "personal",
            Self::Project => "project",
            Self::Env => "env",
            Self::Invocation => "invocation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRoutingMode {
    Adaptive,
    Fixed,
    Native,
}

impl ModelRoutingMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::Fixed => "fixed",
            Self::Native => "native",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "adaptive" => Some(Self::Adaptive),
            "fixed" => Some(Self::Fixed),
            "native" => Some(Self::Native),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFallback {
    Next,
    Native,
}

impl ModelFallback {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Next => "next",
            Self::Native => "native",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "next" => Some(Self::Next),
            "native" => Some(Self::Native),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelTiers {
    pub economy: String,
    pub balanced: String,
    pub advanced: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostModelOverrides {
    pub tiers: BTreeMap<String, String>,
    pub reasoning: BTreeMap<String, String>,
    pub roles: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsConfig {
    pub routing: ModelRoutingMode,
    pub auto_escalate: bool,
    pub max_escalations: u8,
    pub fallback: ModelFallback,
    pub tiers: ModelTiers,
    pub roles: BTreeMap<String, Vec<String>>,
    pub hosts: BTreeMap<String, HostModelOverrides>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanningConfig {
    pub clarification_gate: bool,
    pub understanding_threshold: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxConcurrency {
    Auto,
    Fixed(usize),
}

impl MaxConcurrency {
    fn parse_str(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("auto") {
            return Some(Self::Auto);
        }
        let n = trimmed.parse::<usize>().ok()?;
        if (1..=64).contains(&n) {
            Some(Self::Fixed(n))
        } else {
            None
        }
    }

    fn parse_toml(v: &TomlValue) -> Option<Self> {
        match v {
            TomlValue::Str(s) => Self::parse_str(s),
            TomlValue::Int(n) if (1..=64).contains(n) => Some(Self::Fixed(*n as usize)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    Auto,
    Sequential,
    Isolated,
}

impl ExecutionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Sequential => "sequential",
            Self::Isolated => "isolated",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "sequential" => Some(Self::Sequential),
            "isolated" => Some(Self::Isolated),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParallelConfig {
    pub max_concurrency: MaxConcurrency,
    pub execution_mode: ExecutionMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewSizingConfig {
    pub xs_max_loc: usize,
    pub xs_max_files: usize,
    pub s_max_loc: usize,
    pub s_max_files: usize,
    pub m_max_loc: usize,
    pub m_max_files: usize,
    pub l_max_loc: usize,
    pub l_max_files: usize,
    pub xl_max_loc: usize,
    pub xl_max_files: usize,
}

impl Default for ReviewSizingConfig {
    fn default() -> Self {
        Self {
            xs_max_loc: 100,
            xs_max_files: 3,
            s_max_loc: 300,
            s_max_files: 8,
            m_max_loc: 800,
            m_max_files: 20,
            l_max_loc: 1999,
            l_max_files: 49,
            xl_max_loc: 5000,
            xl_max_files: 100,
        }
    }
}

impl ReviewSizingConfig {
    pub fn violations(&self) -> Vec<String> {
        let mut out = Vec::new();
        let loc_fields = [
            ("xs", self.xs_max_loc),
            ("s", self.s_max_loc),
            ("m", self.m_max_loc),
            ("l", self.l_max_loc),
            ("xl", self.xl_max_loc),
        ];
        let file_fields = [
            ("xs", self.xs_max_files),
            ("s", self.s_max_files),
            ("m", self.m_max_files),
            ("l", self.l_max_files),
            ("xl", self.xl_max_files),
        ];
        for (name, val) in loc_fields {
            if val == 0 {
                out.push(format!("non_positive:review.sizing.{name}_max_loc"));
            }
        }
        for (name, val) in file_fields {
            if val == 0 {
                out.push(format!("non_positive:review.sizing.{name}_max_files"));
            }
        }
        for w in loc_fields.windows(2) {
            if w[0].1 >= w[1].1 {
                out.push(format!("max_loc:{}_max_loc>={}_max_loc", w[0].0, w[1].0));
            }
        }
        for w in file_fields.windows(2) {
            if w[0].1 >= w[1].1 {
                out.push(format!(
                    "max_files:{}_max_files>={}_max_files",
                    w[0].0, w[1].0
                ));
            }
        }
        out
    }

    fn overlay_doc(&self, doc: &TomlDocument) -> Self {
        let mut candidate = self.clone();
        if let Some(tbl) = doc.tables.get("review.sizing") {
            for (k, v) in tbl {
                if let Some(val) = v.as_i64().and_then(|n| (n > 0).then_some(n as usize)) {
                    match k.as_str() {
                        "xs_max_loc" => candidate.xs_max_loc = val,
                        "xs_max_files" => candidate.xs_max_files = val,
                        "s_max_loc" => candidate.s_max_loc = val,
                        "s_max_files" => candidate.s_max_files = val,
                        "m_max_loc" => candidate.m_max_loc = val,
                        "m_max_files" => candidate.m_max_files = val,
                        "l_max_loc" => candidate.l_max_loc = val,
                        "l_max_files" => candidate.l_max_files = val,
                        "xl_max_loc" => candidate.xl_max_loc = val,
                        "xl_max_files" => candidate.xl_max_files = val,
                        _ => {}
                    }
                }
            }
        }
        candidate
    }

    pub fn validate(&self) -> Result<(), String> {
        let locs = [
            self.xs_max_loc,
            self.s_max_loc,
            self.m_max_loc,
            self.l_max_loc,
            self.xl_max_loc,
        ];
        let files = [
            self.xs_max_files,
            self.s_max_files,
            self.m_max_files,
            self.l_max_files,
            self.xl_max_files,
        ];
        if locs.contains(&0) || files.contains(&0) {
            return Err("review.sizing thresholds must be positive".to_string());
        }
        for w in locs.windows(2) {
            if w[0] >= w[1] {
                return Err(
                    "review.sizing *_max_loc thresholds must be strictly increasing (xs < s < m < l < xl)"
                        .to_string(),
                );
            }
        }
        for w in files.windows(2) {
            if w[0] >= w[1] {
                return Err(
                    "review.sizing *_max_files thresholds must be strictly increasing (xs < s < m < l < xl)"
                        .to_string(),
                );
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewBugbotMode {
    Off,
    Auto,
    Required,
}

impl ReviewBugbotMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "auto" => Some(Self::Auto),
            "required" => Some(Self::Required),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Required => "required",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewConfig {
    pub bugbot: ReviewBugbotMode,
    pub max_iterations: u32,
    pub max_loc_per_unit: usize,
    pub max_files_per_unit: usize,
    pub sizing: ReviewSizingConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HooksConfig {
    pub enabled: bool,
    pub mode: HookMode,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: HookMode::Enforce,
        }
    }
}

impl HooksConfig {
    /// Returns the effective hook mode taking `enabled` into account.
    pub fn effective_mode(self) -> HookMode {
        if self.enabled {
            self.mode
        } else {
            HookMode::Off
        }
    }
}

pub const DEFAULT_PACKET_MAX_BYTES: usize = 4096;
pub const MIN_PACKET_MAX_BYTES: usize = 1024;
pub const MAX_PACKET_MAX_BYTES: usize = 32768;

/// Context packet budgeting mode (`adaptive` bounded packets vs `native` unbounded output).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContextMode {
    #[default]
    Adaptive,
    Native,
}

impl ContextMode {
    /// Parses `adaptive` or `native` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "adaptive" => Ok(Self::Adaptive),
            "native" => Ok(Self::Native),
            other => Err(format!(
                "invalid context mode '{other}'; expected adaptive or native"
            )),
        }
    }

    /// Returns the canonical lowercase string form of the mode.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::Native => "native",
        }
    }
}

/// Configuration for adaptive task context packet sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextConfig {
    pub mode: ContextMode,
    pub packet_max_bytes: usize,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            mode: ContextMode::Adaptive,
            packet_max_bytes: DEFAULT_PACKET_MAX_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B3Config {
    pub models: ModelsConfig,
    pub planning: PlanningConfig,
    pub parallel: ParallelConfig,
    pub review: ReviewConfig,
    pub hooks: HooksConfig,
    pub context: ContextConfig,
}

impl Default for B3Config {
    fn default() -> Self {
        let mut roles = BTreeMap::new();
        roles.insert(
            "main".to_string(),
            vec!["balanced".to_string(), "advanced".to_string()],
        );
        for r in [
            "planning",
            "implementation",
            "research",
            "reviewer",
            "fixer",
        ] {
            roles.insert(
                r.to_string(),
                vec![
                    "economy".to_string(),
                    "balanced".to_string(),
                    "advanced".to_string(),
                ],
            );
        }
        roles.insert(
            "security_reviewer".to_string(),
            vec!["advanced".to_string()],
        );
        for r in ["debugging", "architecture_reviewer", "performance_reviewer"] {
            roles.insert(
                r.to_string(),
                vec!["balanced".to_string(), "advanced".to_string()],
            );
        }

        Self {
            models: ModelsConfig {
                routing: ModelRoutingMode::Adaptive,
                auto_escalate: true,
                max_escalations: 2,
                fallback: ModelFallback::Next,
                tiers: ModelTiers {
                    economy: "auto".to_string(),
                    balanced: "auto".to_string(),
                    advanced: "auto".to_string(),
                },
                roles,
                hosts: BTreeMap::new(),
            },
            planning: PlanningConfig {
                clarification_gate: true,
                understanding_threshold: 96,
            },
            parallel: ParallelConfig {
                max_concurrency: MaxConcurrency::Auto,
                execution_mode: ExecutionMode::Auto,
            },
            review: ReviewConfig {
                bugbot: ReviewBugbotMode::Off,
                max_iterations: 5,
                max_loc_per_unit: 5000,
                max_files_per_unit: 100,
                sizing: ReviewSizingConfig::default(),
            },
            hooks: HooksConfig {
                enabled: true,
                mode: HookMode::Enforce,
            },
            context: ContextConfig::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedConfig {
    pub config: B3Config,
    pub sources: BTreeMap<String, ConfigSource>,
    pub warnings: Vec<String>,
    pub invalid_keys: BTreeMap<String, Vec<String>>,
    pub layer_errors: Vec<String>,
    pub personal_path: PathBuf,
    pub project_path: Option<PathBuf>,
    pub files_read: usize,
}

impl ResolvedConfig {
    pub fn key_validation_error(&self, canonical_key: &str) -> Option<String> {
        if let Some(errs) = self
            .invalid_keys
            .get(canonical_key)
            .filter(|errs| !errs.is_empty())
        {
            return Some(errs.join("; "));
        }
        if canonical_key == "review.bugbot" && !self.layer_errors.is_empty() {
            return Some(self.layer_errors.join("; "));
        }
        None
    }
}

const STATIC_SCALAR_KEYS: [&str; 29] = [
    "models.routing",
    "models.auto_escalate",
    "models.max_escalations",
    "models.fallback",
    "models.tiers.economy",
    "models.tiers.balanced",
    "models.tiers.advanced",
    "planning.clarification_gate",
    "planning.understanding_threshold",
    "parallel.max_concurrency",
    "parallel.execution_mode",
    "review.bugbot",
    "review.max_iterations",
    "review.max_loc_per_unit",
    "review.max_files_per_unit",
    "review.sizing.xs_max_loc",
    "review.sizing.xs_max_files",
    "review.sizing.s_max_loc",
    "review.sizing.s_max_files",
    "review.sizing.m_max_loc",
    "review.sizing.m_max_files",
    "review.sizing.l_max_loc",
    "review.sizing.l_max_files",
    "review.sizing.xl_max_loc",
    "review.sizing.xl_max_files",
    "hooks.enabled",
    "hooks.mode",
    "context.mode",
    "context.packet_max_bytes",
];

fn default_sources() -> BTreeMap<String, ConfigSource> {
    let mut s = BTreeMap::new();
    for k in STATIC_SCALAR_KEYS {
        s.insert(k.to_string(), ConfigSource::Default);
    }
    for r in ROLE_NAMES {
        s.insert(format!("models.roles.{r}"), ConfigSource::Default);
    }
    s
}

fn is_unc_or_control(raw: &str) -> bool {
    let trimmed = raw.trim();
    has_control_chars(trimmed) || is_unc_or_network_path(trimmed, Path::new(trimmed))
}

fn validate_safe_config_path(cwd: &Path, trimmed: &str, label: &str) -> Result<PathBuf, String> {
    if is_unc_or_control(trimmed) {
        return Err(format!(
            "ignoring unsafe {label} (UNC/network or control chars)"
        ));
    }
    let cand = PathBuf::from(trimmed);
    if has_reparse_in_path_steps(cwd, &cand) {
        return Err(format!(
            "ignoring unsafe {label} (symlink or reparse point)"
        ));
    }
    Ok(resolve_unresolved_path(cwd, trimmed))
}

fn resolve_user_home_for_config(user_home: Option<&Path>) -> Option<PathBuf> {
    resolve_user_home_checked(user_home).ok()
}

fn resolve_user_home_checked(user_home: Option<&Path>) -> Result<PathBuf, String> {
    crate::fs::resolve_user_home_checked(user_home).map_err(|e| {
        if e.message.contains("USERPROFILE/HOME unset") {
            "no HOME or USERPROFILE set; ignoring personal config path".to_string()
        } else {
            format!("{}; ignoring personal config path", e.message)
        }
    })
}

enum PersonalPathErr {
    Env(String),
    Home(String),
}

#[cfg(test)]
thread_local! {
    static TEST_CONFIG_PERSONAL_OVERRIDE: std::cell::RefCell<Option<Option<String>>> =
        const { std::cell::RefCell::new(None) };
    static TEST_HOOK_MODE_OVERRIDE: std::cell::RefCell<Option<Option<String>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn swap_test_config_personal_override(
    next: Option<Option<String>>,
) -> Option<Option<String>> {
    TEST_CONFIG_PERSONAL_OVERRIDE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), next))
}

#[cfg(test)]
pub(crate) fn swap_test_hook_mode_override(next: Option<Option<String>>) -> Option<Option<String>> {
    TEST_HOOK_MODE_OVERRIDE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), next))
}

fn read_personal_config_env() -> Option<String> {
    #[cfg(test)]
    if let Some(ov) = TEST_CONFIG_PERSONAL_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return ov;
    }
    std::env::var("B3_CONFIG_PERSONAL").ok()
}

fn read_hook_mode_env() -> Option<String> {
    #[cfg(test)]
    if let Some(ov) = TEST_HOOK_MODE_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return ov;
    }
    std::env::var("B3_HOOK_MODE").ok()
}

fn resolve_personal_config_path_inner(
    user_home: Option<&Path>,
) -> Result<PathBuf, PersonalPathErr> {
    if let Some(env_p) = read_personal_config_env() {
        let trimmed = env_p.trim();
        if !trimmed.is_empty() {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            return validate_safe_config_path(&cwd, trimmed, "B3_CONFIG_PERSONAL path")
                .map_err(PersonalPathErr::Env);
        }
    }
    resolve_user_home_checked(user_home)
        .map(|h| h.join(".b3").join("config.toml"))
        .map_err(PersonalPathErr::Home)
}

pub fn resolve_personal_config_path(user_home: Option<&Path>) -> Result<PathBuf, String> {
    resolve_personal_config_path_inner(user_home).map_err(|e| match e {
        PersonalPathErr::Env(msg) | PersonalPathErr::Home(msg) => msg,
    })
}

pub fn resolve_personal_config_path_with_fallback(
    user_home: Option<&Path>,
    warnings: &mut Vec<String>,
) -> Option<PathBuf> {
    match resolve_personal_config_path_inner(user_home) {
        Ok(p) => Some(p),
        Err(PersonalPathErr::Env(msg)) => {
            warnings.push(msg);
            resolve_user_home_for_config(user_home).map(|h| h.join(".b3").join("config.toml"))
        }
        Err(PersonalPathErr::Home(msg)) => {
            warnings.push(msg);
            None
        }
    }
}

fn path_has_reparse(path: &Path) -> bool {
    if let Ok(cwd) = std::env::current_dir() {
        has_reparse_in_path_steps(&cwd, path)
    } else {
        is_reparse_or_symlink(path) || find_reparse_in_path_hierarchy(path).is_some()
    }
}

fn read_file_bounded(path: &Path, max_bytes: usize, label: &str) -> Result<String, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot stat {label} ({}): {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!(
            "ignoring {label} at {} (not a regular file)",
            path.display()
        ));
    }
    if meta.len() > max_bytes as u64 {
        return Err(format!(
            "ignoring {label} at {} (exceeds max size of {max_bytes} bytes)",
            path.display()
        ));
    }
    fs::read_to_string(path).map_err(|e| format!("cannot read {label} ({}): {e}", path.display()))
}

fn check_project_config_not_git_tracked(path: &Path, label: &str) -> Result<(), String> {
    if label != "project config" {
        return Ok(());
    }
    crate::git::ensure_worktree_path_untracked(path, label)
}

fn read_toml_if_safe(path: &Path, label: &str) -> Option<Result<TomlDocument, String>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(Err(format!(
                "cannot stat {label} ({}): {e}",
                path.display()
            )));
        }
    };
    if is_reparse_or_symlink_meta(&meta) || path.parent().is_some_and(path_has_reparse) {
        return Some(Err(format!(
            "ignoring {label} at {} (symlink or reparse point rejected)",
            path.display()
        )));
    }
    if !meta.is_file() {
        return Some(Err(format!(
            "ignoring {label} at {} (not a regular file)",
            path.display()
        )));
    }
    if let Err(msg) = check_project_config_not_git_tracked(path, label) {
        return Some(Err(msg));
    }
    if meta.len() > MAX_TOML_BYTES as u64 {
        return Some(Err(format!(
            "ignoring {label} at {} (exceeds max size of {MAX_TOML_BYTES} bytes)",
            path.display()
        )));
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return Some(Err(format!(
                "cannot read {label} ({}): {e}",
                path.display()
            )));
        }
    };
    match parse_toml_strict(&raw) {
        Ok(doc) => Some(Ok(doc)),
        Err(e) => Some(Err(format!(
            "invalid TOML in {label} ({}): {e}",
            path.display()
        ))),
    }
}

fn apply_hooks_table(
    tbl: &BTreeMap<String, TomlValue>,
    layer: ConfigSource,
    label: &str,
    hooks: &mut HooksConfig,
    mut sources: Option<&mut BTreeMap<String, ConfigSource>>,
    warnings: &mut Vec<String>,
) {
    for (k, v) in tbl {
        match k.as_str() {
            "enabled" => {
                if let Some(b) = v.as_bool() {
                    hooks.enabled = b;
                    if let Some(ref mut s) = sources {
                        s.insert("hooks.enabled".to_string(), layer);
                    }
                } else {
                    warnings.push(format!(
                        "{label}: invalid hooks.enabled; keeping previous value"
                    ));
                }
            }
            "mode" => {
                if let Some(Ok(m)) = v.as_str().map(HookMode::parse) {
                    hooks.mode = m;
                    if let Some(ref mut s) = sources {
                        s.insert("hooks.mode".to_string(), layer);
                    }
                } else {
                    warnings.push(format!(
                        "{label}: invalid hooks.mode (expected enforce|audit|off); keeping previous value"
                    ));
                }
            }
            other => warnings.push(format!("{label}: unknown key hooks.{other}")),
        }
    }
}

fn apply_hook_mode_env(
    hooks: &mut HooksConfig,
    mut sources: Option<&mut BTreeMap<String, ConfigSource>>,
    warnings: &mut Vec<String>,
) {
    if let Some(val) = read_hook_mode_env() {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            if has_control_chars(trimmed) {
                warnings.push("B3_HOOK_MODE: ignoring value with control characters".to_string());
            } else if let Ok(mode) = HookMode::parse(trimmed) {
                hooks.mode = mode;
                hooks.enabled = mode != HookMode::Off;
                if let Some(ref mut s) = sources {
                    s.insert("hooks.mode".to_string(), ConfigSource::Env);
                    s.insert("hooks.enabled".to_string(), ConfigSource::Env);
                }
            } else {
                warnings.push(format!("B3_HOOK_MODE: invalid hooks.mode='{trimmed}'"));
            }
        }
    }
}

fn apply_context_table(
    tbl: &BTreeMap<String, TomlValue>,
    layer: ConfigSource,
    label: &str,
    context: &mut ContextConfig,
    mut sources: Option<&mut BTreeMap<String, ConfigSource>>,
    warnings: &mut Vec<String>,
) {
    for (k, v) in tbl {
        match k.as_str() {
            "mode" => {
                if let Some(Ok(m)) = v.as_str().map(ContextMode::parse) {
                    context.mode = m;
                    record_source(&mut sources, "context.mode".to_string(), layer);
                } else {
                    warnings.push(format!(
                        "{label}: invalid context.mode (expected adaptive|native); keeping previous value"
                    ));
                }
            }
            "packet_max_bytes" => {
                if let Some(n) = v.as_i64().filter(|n| {
                    (MIN_PACKET_MAX_BYTES as i64..=MAX_PACKET_MAX_BYTES as i64).contains(n)
                }) {
                    context.packet_max_bytes = n as usize;
                    record_source(&mut sources, "context.packet_max_bytes".to_string(), layer);
                } else {
                    warnings.push(format!(
                        "{label}: invalid context.packet_max_bytes (expected {MIN_PACKET_MAX_BYTES}-{MAX_PACKET_MAX_BYTES}); keeping previous value"
                    ));
                }
            }
            other => warnings.push(format!("{label}: unknown key context.{other}")),
        }
    }
}

fn apply_context_mode_env(
    context: &mut ContextConfig,
    mut sources: Option<&mut BTreeMap<String, ConfigSource>>,
    warnings: &mut Vec<String>,
) {
    if let Ok(val) = std::env::var("B3_CONTEXT_MODE") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            if has_control_chars(trimmed) {
                warnings
                    .push("B3_CONTEXT_MODE: ignoring value with control characters".to_string());
            } else if let Ok(mode) = ContextMode::parse(trimmed) {
                context.mode = mode;
                if let Some(ref mut s) = sources {
                    s.insert("context.mode".to_string(), ConfigSource::Env);
                }
            } else {
                warnings.push(format!("B3_CONTEXT_MODE: invalid context.mode='{trimmed}'"));
            }
        }
    }
}

/// Fast hot-path `[hooks]` resolver (0 Git calls, bounded personal TOML read only).
/// Hook preferences are resolved exclusively from `cli_mode > B3_HOOK_MODE > personal_toml > defaults`.
pub fn resolve_hooks_config_from_paths(
    personal_toml: Option<&Path>,
    cli_mode: Option<HookMode>,
) -> (HooksConfig, Vec<String>) {
    let mut hooks = HooksConfig::default();
    let mut warnings = Vec::new();

    if let Some(p) = personal_toml {
        if let Some(res) = read_toml_if_safe(p, "personal config") {
            match res {
                Ok(doc) => {
                    if let Some(tbl) = doc.tables.get("hooks") {
                        apply_hooks_table(
                            tbl,
                            ConfigSource::Personal,
                            "personal config",
                            &mut hooks,
                            None,
                            &mut warnings,
                        );
                    }
                }
                Err(e) => warnings.push(e),
            }
        }
    }

    apply_hook_mode_env(&mut hooks, None, &mut warnings);

    if let Some(mode) = cli_mode {
        hooks.mode = mode;
        hooks.enabled = mode != HookMode::Off;
    }

    let prefixed = warnings
        .into_iter()
        .map(|w| {
            if w.starts_with("HOOK_CONFIG_WARN:") {
                w
            } else {
                format!("HOOK_CONFIG_WARN: {w}")
            }
        })
        .collect();
    (hooks, prefixed)
}

fn validate_role_list(arr: &[TomlValue]) -> Result<Vec<String>, String> {
    if arr.is_empty() || arr.len() > 3 {
        return Err("role preference array must have 1 to 3 entries".to_string());
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err("role preference entries must be strings".to_string());
        };
        let t = s.trim();
        if t.is_empty() || has_control_chars(t) {
            return Err(
                "role preference entry must be a non-empty string without control chars"
                    .to_string(),
            );
        }
        out.push(t.to_string());
    }
    Ok(out)
}

fn validate_tier_value(s: &str) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() || has_control_chars(t) {
        return Err("tier model identifier must be non-empty without control chars".to_string());
    }
    Ok(t.to_string())
}

fn validate_reasoning_effort(host: &str, effort: &str) -> Result<String, String> {
    let levels: &[&str] = match host {
        "codex" => &["low", "medium", "high", "xhigh", "max", "ultra"],
        "claude_code" => &["low", "medium", "high", "xhigh", "max"],
        "cursor" | "cursor_cli" => {
            return Err("use the host model identifier or its native effort parameter".to_string())
        }
        _ => {
            return Err(format!(
                "separate subagent reasoning effort is unsupported for '{host}'"
            ))
        }
    };
    let effort = effort.trim();
    if effort == "inherit" || levels.contains(&effort) {
        Ok(effort.to_string())
    } else {
        Err(format!(
            "invalid effort '{effort}'; expected inherit or {}",
            levels.join(", ")
        ))
    }
}

fn canonical_role_key(raw: &str) -> Option<&'static str> {
    let k = raw.trim();
    match k {
        "main" => Some("main"),
        "planning" | "b3-planner" => Some("planning"),
        "implementation" => Some("implementation"),
        "debugging" => Some("debugging"),
        "research" => Some("research"),
        "reviewer" | "b3-reviewer" => Some("reviewer"),
        "fixer" | "b3-fixer" => Some("fixer"),
        "security_reviewer" | "b3-security-reviewer" => Some("security_reviewer"),
        "architecture_reviewer" | "b3-architecture-reviewer" => Some("architecture_reviewer"),
        "performance_reviewer" | "b3-performance-reviewer" => Some("performance_reviewer"),
        _ => None,
    }
}

fn record_source(
    sources: &mut Option<&mut BTreeMap<String, ConfigSource>>,
    key: String,
    layer: ConfigSource,
) {
    if let Some(s) = sources.as_deref_mut() {
        s.insert(key, layer);
    }
}

fn apply_doc(
    doc: &TomlDocument,
    layer: ConfigSource,
    label: &str,
    cfg: &mut B3Config,
    mut sources: Option<&mut BTreeMap<String, ConfigSource>>,
    warnings: &mut Vec<String>,
    mut invalid_keys: Option<&mut BTreeMap<String, Vec<String>>>,
) {
    for (tbl_name, tbl) in &doc.tables {
        match tbl_name.as_str() {
            "models" => {
                for (k, v) in tbl {
                    match k.as_str() {
                        "routing" => {
                            if let Some(mode) = v.as_str().and_then(ModelRoutingMode::parse) {
                                cfg.models.routing = mode;
                                record_source(&mut sources, "models.routing".to_string(), layer);
                            } else {
                                warnings.push(format!(
                                    "{label}: invalid models.routing; keeping previous value"
                                ));
                            }
                        }
                        "auto_escalate" => {
                            if let Some(b) = v.as_bool() {
                                cfg.models.auto_escalate = b;
                                record_source(
                                    &mut sources,
                                    "models.auto_escalate".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!(
                                    "{label}: invalid models.auto_escalate; keeping previous value"
                                ));
                            }
                        }
                        "max_escalations" => {
                            if let Some(n) = v.as_i64().filter(|n| (0..=2).contains(n)) {
                                cfg.models.max_escalations = n as u8;
                                record_source(
                                    &mut sources,
                                    "models.max_escalations".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid models.max_escalations (expected 0-2); keeping previous value"));
                            }
                        }
                        "fallback" => {
                            if let Some(fb) = v.as_str().and_then(ModelFallback::parse) {
                                cfg.models.fallback = fb;
                                record_source(&mut sources, "models.fallback".to_string(), layer);
                            } else {
                                warnings.push(format!(
                                    "{label}: invalid models.fallback; keeping previous value"
                                ));
                            }
                        }
                        other => warnings.push(format!("{label}: unknown key models.{other}")),
                    }
                }
            }
            "models.tiers" => {
                for (k, v) in tbl {
                    match k.as_str() {
                        "economy" | "balanced" | "advanced" => {
                            if let Some(Ok(val)) = v.as_str().map(validate_tier_value) {
                                match k.as_str() {
                                    "economy" => cfg.models.tiers.economy = val,
                                    "balanced" => cfg.models.tiers.balanced = val,
                                    "advanced" => cfg.models.tiers.advanced = val,
                                    _ => {}
                                }
                                record_source(&mut sources, format!("models.tiers.{k}"), layer);
                            } else {
                                warnings.push(format!(
                                    "{label}: invalid models.tiers.{k}; keeping previous value"
                                ));
                            }
                        }
                        other => {
                            warnings.push(format!("{label}: unknown key models.tiers.{other}"))
                        }
                    }
                }
            }
            "models.roles" => {
                for (k, v) in tbl {
                    let Some(role_k) = canonical_role_key(k) else {
                        warnings.push(format!("{label}: unknown key models.roles.{k}"));
                        continue;
                    };
                    match v {
                        TomlValue::Array(arr) => match validate_role_list(arr) {
                            Ok(list) => {
                                cfg.models.roles.insert(role_k.to_string(), list);
                                record_source(&mut sources, format!("models.roles.{role_k}"), layer);
                            }
                            Err(e) => warnings.push(format!("{label}: models.roles.{role_k}: {e}")),
                        },
                        TomlValue::Str(s) => match validate_tier_value(s) {
                            Ok(single) => {
                                cfg.models.roles.insert(role_k.to_string(), vec![single]);
                                record_source(&mut sources, format!("models.roles.{role_k}"), layer);
                            }
                            Err(e) => warnings.push(format!("{label}: models.roles.{role_k}: {e}")),
                        },
                        _ => warnings.push(format!("{label}: invalid models.roles.{role_k}; expected 1-3 entry string array")),
                    }
                }
            }
            t if t.starts_with("models.hosts.") => {
                let rest = &t["models.hosts.".len()..];
                if let Some((host_raw, sub)) = rest.split_once('.') {
                    let host = canonical_host_key(host_raw);
                    if !host_raw.trim().is_empty() && sub == "reasoning" {
                        for (tier, value) in tbl {
                            let key = format!("models.hosts.{host}.reasoning.{tier}");
                            let parsed =
                                if matches!(tier.as_str(), "economy" | "balanced" | "advanced") {
                                    value
                                        .as_str()
                                        .ok_or_else(|| "expected a string".to_string())
                                        .and_then(|s| validate_reasoning_effort(&host, s))
                                } else {
                                    Err("unknown reasoning tier".to_string())
                                };
                            match parsed {
                                Ok(effort) => {
                                    cfg.models
                                        .hosts
                                        .entry(host.clone())
                                        .or_default()
                                        .reasoning
                                        .insert(tier.clone(), effort);
                                    record_source(&mut sources, key, layer);
                                }
                                Err(err) => warnings
                                    .push(format!("{label}: {key}: {err}; keeping previous value")),
                            }
                        }
                        continue;
                    }
                    if host_raw.trim().is_empty() || sub != "roles" {
                        warnings.push(format!("{label}: unknown table [{t}]"));
                        continue;
                    }
                    for (k, v) in tbl {
                        let Some(role_k) = canonical_role_key(k) else {
                            warnings.push(format!("{label}: unknown key {t}.{k}"));
                            continue;
                        };
                        let parsed = match v {
                            TomlValue::Array(arr) => validate_role_list(arr),
                            TomlValue::Str(s) => validate_tier_value(s).map(|x| vec![x]),
                            _ => Err("expected string array".to_string()),
                        };
                        match parsed {
                            Ok(list) => {
                                cfg.models
                                    .hosts
                                    .entry(host.clone())
                                    .or_default()
                                    .roles
                                    .insert(role_k.to_string(), list);
                                record_source(
                                    &mut sources,
                                    format!("models.hosts.{host}.roles.{role_k}"),
                                    layer,
                                );
                            }
                            Err(e) => warnings.push(format!("{label}: {t}.{role_k}: {e}")),
                        }
                    }
                } else {
                    if rest.trim().is_empty() {
                        warnings.push(format!("{label}: invalid empty host table [{t}]"));
                        continue;
                    }
                    let host = canonical_host_key(rest);
                    for (k, v) in tbl {
                        if matches!(k.as_str(), "economy" | "balanced" | "advanced") {
                            if let Some(Ok(val)) = v.as_str().map(validate_tier_value) {
                                cfg.models
                                    .hosts
                                    .entry(host.clone())
                                    .or_default()
                                    .tiers
                                    .insert(k.clone(), val);
                                record_source(
                                    &mut sources,
                                    format!("models.hosts.{host}.{k}"),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid {t}.{k}"));
                            }
                        } else {
                            warnings.push(format!("{label}: unknown key {t}.{k}"));
                        }
                    }
                }
            }
            "planning" => {
                for (k, v) in tbl {
                    match k.as_str() {
                        "clarification_gate" => {
                            if let Some(b) = v.as_bool() {
                                cfg.planning.clarification_gate = b;
                                record_source(
                                    &mut sources,
                                    "planning.clarification_gate".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid planning.clarification_gate; keeping previous value"));
                            }
                        }
                        "understanding_threshold" => {
                            if let Some(n) = v.as_i64().filter(|n| (1..=100).contains(n)) {
                                cfg.planning.understanding_threshold = n as u8;
                                record_source(
                                    &mut sources,
                                    "planning.understanding_threshold".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid planning.understanding_threshold (expected 1-100); keeping previous value"));
                            }
                        }
                        other => warnings.push(format!("{label}: unknown key planning.{other}")),
                    }
                }
            }
            "parallel" => {
                for (k, v) in tbl {
                    match k.as_str() {
                        "max_concurrency" => {
                            if let Some(mc) = MaxConcurrency::parse_toml(v) {
                                cfg.parallel.max_concurrency = mc;
                                record_source(
                                    &mut sources,
                                    "parallel.max_concurrency".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid parallel.max_concurrency (expected \"auto\" or 1-64); keeping previous value"));
                            }
                        }
                        "execution_mode" => {
                            if let Some(em) = v.as_str().and_then(ExecutionMode::parse) {
                                cfg.parallel.execution_mode = em;
                                record_source(
                                    &mut sources,
                                    "parallel.execution_mode".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid parallel.execution_mode; keeping previous value"));
                            }
                        }
                        other => warnings.push(format!("{label}: unknown key parallel.{other}")),
                    }
                }
            }
            "review" => {
                for (k, v) in tbl {
                    match k.as_str() {
                        "bugbot" => {
                            if let Some(mode) = v.as_str().and_then(ReviewBugbotMode::parse) {
                                cfg.review.bugbot = mode;
                                record_source(&mut sources, "review.bugbot".to_string(), layer);
                                if let Some(ik) = invalid_keys.as_deref_mut() {
                                    ik.remove("review.bugbot");
                                }
                            } else {
                                let msg = format!("{label}: invalid review.bugbot (expected off|auto|required); keeping previous value");
                                warnings.push(msg.clone());
                                if let Some(ik) = invalid_keys.as_deref_mut() {
                                    ik.entry("review.bugbot".to_string()).or_default().push(msg);
                                }
                            }
                        }
                        "max_iterations" => {
                            if let Some(n) = v.as_i64().filter(|n| (1..=20).contains(n)) {
                                cfg.review.max_iterations = n as u32;
                                record_source(
                                    &mut sources,
                                    "review.max_iterations".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid review.max_iterations (expected 1-20); keeping previous value"));
                            }
                        }
                        "max_loc_per_unit" => {
                            if let Some(n) = v.as_i64().filter(|n| (100..=50_000).contains(n)) {
                                cfg.review.max_loc_per_unit = n as usize;
                                record_source(
                                    &mut sources,
                                    "review.max_loc_per_unit".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid review.max_loc_per_unit (expected 100-50000); keeping previous value"));
                            }
                        }
                        "max_files_per_unit" => {
                            if let Some(n) = v.as_i64().filter(|n| (5..=1000).contains(n)) {
                                cfg.review.max_files_per_unit = n as usize;
                                record_source(
                                    &mut sources,
                                    "review.max_files_per_unit".to_string(),
                                    layer,
                                );
                            } else {
                                warnings.push(format!("{label}: invalid review.max_files_per_unit (expected 5-1000); keeping previous value"));
                            }
                        }
                        other => warnings.push(format!("{label}: unknown key review.{other}")),
                    }
                }
            }
            "review.sizing" => {
                let mut candidate = cfg.review.sizing.clone();
                let mut updated_keys = Vec::new();
                for (k, v) in tbl {
                    let Some(n) = v.as_i64().filter(|n| *n > 0) else {
                        warnings.push(format!(
                            "{label}: invalid positive integer for review.sizing.{k}"
                        ));
                        continue;
                    };
                    let val = n as usize;
                    match k.as_str() {
                        "xs_max_loc" => candidate.xs_max_loc = val,
                        "xs_max_files" => candidate.xs_max_files = val,
                        "s_max_loc" => candidate.s_max_loc = val,
                        "s_max_files" => candidate.s_max_files = val,
                        "m_max_loc" => candidate.m_max_loc = val,
                        "m_max_files" => candidate.m_max_files = val,
                        "l_max_loc" => candidate.l_max_loc = val,
                        "l_max_files" => candidate.l_max_files = val,
                        "xl_max_loc" => candidate.xl_max_loc = val,
                        "xl_max_files" => candidate.xl_max_files = val,
                        other => {
                            warnings.push(format!("{label}: unknown key review.sizing.{other}"));
                            continue;
                        }
                    }
                    updated_keys.push(k.clone());
                }
                if !updated_keys.is_empty() {
                    if let Err(e) = candidate.validate() {
                        warnings.push(format!(
                            "{label}: {e}; reverting review.sizing to previous valid layer"
                        ));
                    } else {
                        cfg.review.sizing = candidate;
                        for k in updated_keys {
                            record_source(&mut sources, format!("review.sizing.{k}"), layer);
                        }
                    }
                }
            }
            "hooks" => {
                if layer == ConfigSource::Project {
                    warnings.push(format!(
                        "{label}: ignoring [hooks] in project config (hook preferences come from personal config, B3_HOOK_MODE, CLI overrides, and defaults)"
                    ));
                } else {
                    apply_hooks_table(
                        tbl,
                        layer,
                        label,
                        &mut cfg.hooks,
                        sources.as_deref_mut(),
                        warnings,
                    );
                }
            }
            "context" => {
                apply_context_table(
                    tbl,
                    layer,
                    label,
                    &mut cfg.context,
                    sources.as_deref_mut(),
                    warnings,
                );
            }
            "state" => {
                warnings.push(format!(
                    "{label}: unknown section [state] (legacy [state] section was removed in v2.0; remove it from config.toml)"
                ));
            }
            other => {
                let disp = if other.is_empty() { "<root>" } else { other };
                warnings.push(format!(
                    "{label}: unknown section [{disp}] (valid sections: models, models.tiers, models.roles, models.hosts.<host>, models.hosts.<host>.roles, models.hosts.<host>.reasoning, planning, parallel, review, review.sizing, hooks, context)"
                ));
            }
        }
    }
}

fn apply_string_override(
    key: &str,
    raw_val: &str,
    layer: ConfigSource,
    label: &str,
    resolved: &mut ResolvedConfig,
) {
    let k = key.trim();
    let v = raw_val.trim();
    match parse_cli_value_for_key(k, v) {
        Ok(toml_val) => {
            let mut mini_doc = TomlDocument::default();
            let (tbl, fld) = k.rsplit_once('.').unwrap_or(("", k));
            mini_doc
                .tables
                .entry(tbl.to_string())
                .or_default()
                .insert(fld.to_string(), toml_val);
            apply_doc(
                &mini_doc,
                layer,
                label,
                &mut resolved.config,
                Some(&mut resolved.sources),
                &mut resolved.warnings,
                Some(&mut resolved.invalid_keys),
            );
            if k == "hooks.mode" && matches!(layer, ConfigSource::Invocation | ConfigSource::Env) {
                resolved.config.hooks.enabled = resolved.config.hooks.mode != HookMode::Off;
                resolved.sources.insert("hooks.enabled".to_string(), layer);
            }
        }
        Err(_) => {
            let msg = format!("{label}: invalid {k}='{v}'");
            resolved.warnings.push(msg.clone());
            if let Ok(canon) = canonicalize_config_key(k) {
                resolved.invalid_keys.entry(canon).or_default().push(msg);
            }
        }
    }
}

/// Resolves trusted personal preferences only (`personal config > built-in defaults`),
/// ignoring project `.b3/config.toml`, environment overrides, and CLI invocation overrides.
/// Used by global host installers so project-local or transient settings never leak into global agents.
pub fn resolve_personal_config(user_home: Option<&Path>) -> ResolvedConfig {
    let mut cfg = B3Config::default();
    let mut sources = default_sources();
    let mut warnings = Vec::new();
    let mut invalid_keys = BTreeMap::new();
    let mut layer_errors = Vec::new();
    let mut files_read = 0usize;

    let env_personal_set = read_personal_config_env().is_some_and(|s| !s.trim().is_empty());
    let warn_before = warnings.len();
    let personal_path_opt = resolve_personal_config_path_with_fallback(user_home, &mut warnings);
    if env_personal_set && warnings.len() > warn_before {
        layer_errors.extend(warnings[warn_before..].iter().cloned());
    }
    if let Some(ref personal_path) = personal_path_opt {
        if let Some(res) = read_toml_if_safe(personal_path, "personal config") {
            files_read += 1;
            match res {
                Ok(doc) => apply_doc(
                    &doc,
                    ConfigSource::Personal,
                    "personal",
                    &mut cfg,
                    Some(&mut sources),
                    &mut warnings,
                    Some(&mut invalid_keys),
                ),
                Err(e) => {
                    warnings.push(e.clone());
                    layer_errors.push(e);
                }
            }
        }
    }

    ResolvedConfig {
        config: cfg,
        sources,
        warnings,
        invalid_keys,
        layer_errors,
        personal_path: personal_path_opt.unwrap_or_default(),
        project_path: None,
        files_read,
    }
}

/// Resolves effective preferences once per invocation using the strict 5-layer precedence:
/// `invocation > env > project config > personal config > built-in defaults`.
pub fn resolve_config(
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
    invocation_overrides: &[(String, String)],
) -> ResolvedConfig {
    let mut resolved = resolve_personal_config(user_home);

    let project_path = repo_root.map(|r| r.join(".b3").join("config.toml"));
    resolved.project_path.clone_from(&project_path);
    if let Some(ref proj_p) = project_path {
        if let Some(res) = read_toml_if_safe(proj_p, "project config") {
            resolved.files_read += 1;
            match res {
                Ok(doc) => apply_doc(
                    &doc,
                    ConfigSource::Project,
                    "project",
                    &mut resolved.config,
                    Some(&mut resolved.sources),
                    &mut resolved.warnings,
                    Some(&mut resolved.invalid_keys),
                ),
                Err(e) => {
                    resolved.warnings.push(e.clone());
                    resolved.layer_errors.push(e);
                }
            }
        }
    }

    for (env_name, dot_key) in [
        ("B3_MODEL_ROUTING", "models.routing"),
        ("B3_MAX_CONCURRENCY", "parallel.max_concurrency"),
        ("B3_EXECUTION_MODE", "parallel.execution_mode"),
        ("B3_CLARIFICATION_GATE", "planning.clarification_gate"),
        (
            "B3_UNDERSTANDING_THRESHOLD",
            "planning.understanding_threshold",
        ),
    ] {
        if let Ok(val) = std::env::var(env_name) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                apply_string_override(dot_key, trimmed, ConfigSource::Env, env_name, &mut resolved);
            }
        }
    }

    apply_hook_mode_env(
        &mut resolved.config.hooks,
        Some(&mut resolved.sources),
        &mut resolved.warnings,
    );
    apply_context_mode_env(
        &mut resolved.config.context,
        Some(&mut resolved.sources),
        &mut resolved.warnings,
    );

    for (k, v) in invocation_overrides {
        apply_string_override(k, v, ConfigSource::Invocation, "invocation", &mut resolved);
    }

    resolved
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComplexityLevel {
    Low,
    Medium,
    High,
}

impl ComplexityLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" | "l1" => Ok(Self::Low),
            "medium" | "med" | "l2" => Ok(Self::Medium),
            "high" | "l3" => Ok(Self::High),
            other => Err(format!(
                "invalid complexity '{other}'; expected low|medium|high"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RiskTier {
    Low = 1,
    Medium = 2,
    High = 3,
    Critical = 4,
}

impl RiskTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
            Self::Critical => "CRITICAL",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_uppercase().as_str() {
            "LOW" => Ok(Self::Low),
            "MEDIUM" => Ok(Self::Medium),
            "HIGH" => Ok(Self::High),
            "CRITICAL" => Ok(Self::Critical),
            other => Err(format!(
                "invalid risk '{other}'; expected LOW|MEDIUM|HIGH|CRITICAL"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscalationTrigger {
    RepeatedReasoningFailure,
    DesignContradiction,
    SystemicReviewFinding,
    ComplexityIncrease,
    RiskIncrease,
    HypothesesExhausted,
    OrdinaryTestFailure,
    MissingDependency,
    EnvironmentSetup,
    FlakyInfra,
    NetworkFailure,
    BaselineFailure,
}

impl EscalationTrigger {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "repeated_reasoning_failure" => Ok(Self::RepeatedReasoningFailure),
            "design_contradiction" => Ok(Self::DesignContradiction),
            "systemic_review_finding" => Ok(Self::SystemicReviewFinding),
            "complexity_increase" => Ok(Self::ComplexityIncrease),
            "risk_increase" => Ok(Self::RiskIncrease),
            "hypotheses_exhausted" => Ok(Self::HypothesesExhausted),
            "ordinary_test_failure" => Ok(Self::OrdinaryTestFailure),
            "missing_dependency" => Ok(Self::MissingDependency),
            "environment_setup" => Ok(Self::EnvironmentSetup),
            "flaky_infra" => Ok(Self::FlakyInfra),
            "network_failure" => Ok(Self::NetworkFailure),
            "baseline_failure" => Ok(Self::BaselineFailure),
            other => Err(format!("unknown escalation trigger '{other}'")),
        }
    }

    pub fn is_valid_reasoning_trigger(&self) -> bool {
        matches!(
            self,
            Self::RepeatedReasoningFailure
                | Self::DesignContradiction
                | Self::SystemicReviewFinding
                | Self::ComplexityIncrease
                | Self::RiskIncrease
                | Self::HypothesesExhausted
        )
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RepeatedReasoningFailure => "repeated_reasoning_failure",
            Self::DesignContradiction => "design_contradiction",
            Self::SystemicReviewFinding => "systemic_review_finding",
            Self::ComplexityIncrease => "complexity_increase",
            Self::RiskIncrease => "risk_increase",
            Self::HypothesesExhausted => "hypotheses_exhausted",
            Self::OrdinaryTestFailure => "ordinary_test_failure",
            Self::MissingDependency => "missing_dependency",
            Self::EnvironmentSetup => "environment_setup",
            Self::FlakyInfra => "flaky_infra",
            Self::NetworkFailure => "network_failure",
            Self::BaselineFailure => "baseline_failure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCapability {
    pub host: String,
    pub subagent_select: bool,
}

fn canonical_host_key(host_raw: &str) -> String {
    let h = host_raw.trim().to_ascii_lowercase();
    match h.as_str() {
        "cursor-cli" | "cursor_cli" => "cursor_cli".to_string(),
        "claude-code" | "claude_code" | "claude" => "claude_code".to_string(),
        "" => "generic".to_string(),
        _ => h,
    }
}

pub fn host_capabilities(host_raw: &str) -> HostCapability {
    let host = canonical_host_key(host_raw);
    match host.as_str() {
        "cursor" | "codex" | "claude_code" | "antigravity" => HostCapability {
            host,
            subagent_select: true,
        },
        _ => HostCapability {
            host,
            subagent_select: false,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRouteDecision {
    pub role: String,
    pub complexity: String,
    pub risk: String,
    pub selected_tier: String,
    pub requested_model: String,
    pub actual_model: String,
    pub requested_reasoning_effort: Option<String>,
    pub actual_reasoning_effort: String,
    pub selection_reason: String,
    pub fallback_reason: Option<String>,
    pub escalation_count: u8,
    pub capability_warning: Option<String>,
}

fn uses_native_model(model: &str) -> bool {
    model == "auto" || model.eq_ignore_ascii_case("inherit")
}

impl ModelRouteDecision {
    // These are candidate arguments. The caller must check its active tool schema.
    fn dispatch_overrides(&self, host: &str) -> JsonValue {
        let host_k = canonical_host_key(host);
        if matches!(host_k.as_str(), "cursor" | "antigravity") {
            if self.requested_model.eq_ignore_ascii_case("inherit") {
                return JsonValue::Object(vec![(
                    "model".to_string(),
                    JsonValue::String("inherit".to_string()),
                )]);
            }
            return JsonValue::Object(Vec::new());
        }
        let field = match host_k.as_str() {
            "codex" => "reasoning_effort",
            "claude_code" => "effort",
            _ => return JsonValue::Object(Vec::new()),
        };
        let mut fields = Vec::new();
        if !uses_native_model(&self.requested_model) {
            fields.push((
                "model".to_string(),
                JsonValue::String(self.requested_model.clone()),
            ));
        }
        if let Some(effort) = &self.requested_reasoning_effort {
            fields.push((field.to_string(), JsonValue::String(effort.clone())));
        }
        JsonValue::Object(fields)
    }
}

fn resolve_entry_model(cfg: &ModelsConfig, host: &str, entry: &str) -> (String, String) {
    let trimmed = entry.trim();
    if let Some(escaped) = trimmed.strip_prefix("model:") {
        let id = escaped.trim();
        return ("direct".to_string(), id.to_string());
    }
    let host_canon = canonical_host_key(host);
    match trimmed {
        "economy" | "balanced" | "advanced" => {
            let host_override = cfg
                .hosts
                .get(&host_canon)
                .and_then(|h| h.tiers.get(trimmed));
            let resolved = host_override
                .map(|s| s.as_str())
                .unwrap_or_else(|| match trimmed {
                    "economy" => cfg.tiers.economy.as_str(),
                    "balanced" => cfg.tiers.balanced.as_str(),
                    _ => cfg.tiers.advanced.as_str(),
                });
            (trimmed.to_string(), resolved.to_string())
        }
        "auto" => ("inherited".to_string(), "auto".to_string()),
        other => ("direct".to_string(), other.to_string()),
    }
}

/// Checks trigger and budget eligibility. Routing determines whether a distinct target exists.
pub fn evaluate_escalation(
    cfg: &ModelsConfig,
    role_raw: &str,
    host: &str,
    current_escalations: u8,
    trigger: EscalationTrigger,
) -> (bool, &'static str) {
    if !trigger.is_valid_reasoning_trigger() {
        return (false, "ignored_non_reasoning_trigger");
    }
    if !cfg.auto_escalate {
        return (false, "auto_escalate_disabled");
    }
    if current_escalations >= cfg.max_escalations {
        return (false, "max_escalations_reached");
    }
    let Some(role_k) = canonical_role_key(role_raw) else {
        return (false, "unknown_role");
    };
    let host_canon = canonical_host_key(host);
    let entries = cfg
        .hosts
        .get(&host_canon)
        .and_then(|h| h.roles.get(role_k))
        .or_else(|| cfg.roles.get(role_k));
    let len = entries.map(|v| v.len()).unwrap_or(0);
    if len <= 1 {
        return (false, "single_model_role_no_escalation_target");
    }
    (true, "escalated")
}

fn extract_frontmatter_model(raw: &str) -> Option<String> {
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let norm = clean.replace("\r\n", "\n");
    let mut lines = norm.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("model:") {
            let trimmed = rest.trim();
            let unquoted =
                if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
                    || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
                {
                    trimmed[1..trimmed.len() - 1].trim()
                } else {
                    trimmed
                };
            if !unquoted.is_empty() && !unquoted.eq_ignore_ascii_case("inherit") {
                return Some(unquoted.to_string());
            }
            return None;
        }
    }
    None
}

enum MaterializedAgentCheck {
    Clean,
    Pinned(PathBuf, String),
    Unverifiable(PathBuf, &'static str),
}

fn inspect_materialized_agent_model(
    role_k: &str,
    host: &str,
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
) -> MaterializedAgentCheck {
    let file_name = match role_k {
        "planning" => "b3-planner.md".to_string(),
        "reviewer"
        | "fixer"
        | "security_reviewer"
        | "architecture_reviewer"
        | "performance_reviewer" => format!("b3-{}.md", role_k.replace('_', "-")),
        _ => return MaterializedAgentCheck::Clean,
    };
    let home = resolve_user_home_for_config(user_home);
    let candidates: Vec<PathBuf> = match host {
        "cursor" => {
            let mut v = Vec::new();
            if let Some(r) = repo_root {
                v.push(r.join(".cursor").join("agents").join(&file_name));
            }
            if let Some(h) = &home {
                v.push(h.join(".cursor").join("agents").join(&file_name));
            }
            v
        }
        "claude_code" => {
            let mut v = Vec::new();
            if let Some(r) = repo_root {
                v.push(r.join(".claude").join("agents").join(&file_name));
            }
            if let Some(h) = &home {
                v.push(h.join(".claude").join("agents").join(&file_name));
            }
            v
        }
        "antigravity" => home
            .into_iter()
            .map(|h| {
                h.join(".gemini")
                    .join("config")
                    .join("plugins")
                    .join("b3-harness")
                    .join("agents")
                    .join(&file_name)
            })
            .collect(),
        _ => Vec::new(),
    };
    for path in candidates {
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => {
                return MaterializedAgentCheck::Unverifiable(
                    path,
                    "cannot stat generated agent file",
                );
            }
        };
        if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
            return MaterializedAgentCheck::Unverifiable(
                path,
                "symlink/reparse or non-regular file",
            );
        }
        if meta.len() > 65_536 {
            return MaterializedAgentCheck::Unverifiable(path, "exceeds 64 KiB inspection bound");
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            return MaterializedAgentCheck::Unverifiable(path, "unreadable agent file");
        };
        if let Some(model) = extract_frontmatter_model(&raw) {
            return MaterializedAgentCheck::Pinned(path, model);
        }
    }
    MaterializedAgentCheck::Clean
}

/// Deterministic invocation-level strict inheritance model selection (`--inherit`).
#[allow(clippy::too_many_arguments)]
pub fn route_model_inherit(
    role_raw: &str,
    complexity: ComplexityLevel,
    risk: RiskTier,
    host: &str,
    confirmed_model: Option<&str>,
    personal_cfg: Option<&B3Config>,
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
) -> Result<ModelRouteDecision, String> {
    if let Some(c) = confirmed_model.map(str::trim).filter(|s| !s.is_empty()) {
        if has_control_chars(c) {
            return Err("confirmed model contains control characters".to_string());
        }
    }
    let role_k =
        canonical_role_key(role_raw).ok_or_else(|| format!("unknown model role '{role_raw}'"))?;
    let caps = host_capabilities(host);
    let mut model_unverified = false;
    let mut effort_unverified = false;
    let mut warnings: Vec<String> = Vec::new();

    if !caps.subagent_select {
        model_unverified = true;
        effort_unverified = true;
        warnings.push(format!(
            "host '{}' inheritance capability is unverified/unsupported; verify effective model and reasoning effort from host metadata or record UNKNOWN/INCOMPLETE without falling back to a different model",
            caps.host
        ));
    } else {
        if matches!(caps.host.as_str(), "cursor" | "antigravity" | "claude_code")
            && matches!(
                role_k,
                "planning"
                    | "reviewer"
                    | "fixer"
                    | "security_reviewer"
                    | "architecture_reviewer"
                    | "performance_reviewer"
            )
        {
            match inspect_materialized_agent_model(role_k, &caps.host, repo_root, user_home) {
                MaterializedAgentCheck::Pinned(agent_path, static_model) => {
                    model_unverified = true;
                    effort_unverified = true;
                    warnings.push(format!(
                        "--inherit conflicts with generated agent file '{}' pinning model '{}' on '{}' for role '{role_k}'; dispatch via canonical role prompt or dynamic subagent with explicit model inheritance instead of the static-pinned agent definition (never rewrite shared agent files at runtime)",
                        agent_path.display(),
                        static_model,
                        caps.host
                    ));
                }
                MaterializedAgentCheck::Unverifiable(agent_path, reason) => {
                    model_unverified = true;
                    effort_unverified = true;
                    warnings.push(format!(
                        "cannot verify generated agent file '{}' on '{}' for role '{role_k}' ({reason}); record UNKNOWN/INCOMPLETE and do not rely on unverified inheritance",
                        agent_path.display(),
                        caps.host
                    ));
                }
                MaterializedAgentCheck::Clean => {
                    if matches!(caps.host.as_str(), "cursor" | "antigravity") {
                        if let Some(static_model) = personal_cfg.and_then(|pcfg| {
                            crate::adapters::common::resolve_host_agent_model(
                                pcfg, role_k, &caps.host,
                            )
                        }) {
                            model_unverified = true;
                            effort_unverified = true;
                            warnings.push(format!(
                                "--inherit conflicts with materialized static model '{static_model}' on '{}' for role '{role_k}'; dispatch via canonical role prompt or dynamic subagent with model inheritance instead of the static-pinned agent definition (never rewrite shared agent files at runtime)",
                                caps.host
                            ));
                        }
                    }
                }
            }
        }
        if caps.host == "claude_code" {
            if let Some(eff_env) = std::env::var("CLAUDE_CODE_EFFORT_LEVEL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                effort_unverified = true;
                warnings.push(format!(
                    "external CLAUDE_CODE_EFFORT_LEVEL='{eff_env}' env override may override child reasoning effort on 'claude_code'; record UNKNOWN/INCOMPLETE unless confirmed from host metadata"
                ));
            }
        }
    }

    let capability_warning = if warnings.is_empty() {
        None
    } else {
        Some(format!("CAPABILITY_WARNING: {}", warnings.join(". ")))
    };
    let actual_model = confirmed_model
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            if model_unverified {
                "UNKNOWN".to_string()
            } else {
                "INHERITED".to_string()
            }
        });
    let actual_reasoning_effort = if effort_unverified {
        "UNKNOWN".to_string()
    } else {
        "INHERITED".to_string()
    };
    Ok(ModelRouteDecision {
        role: role_k.to_string(),
        complexity: complexity.as_str().to_string(),
        risk: risk.as_str().to_string(),
        selected_tier: "inherited".to_string(),
        requested_model: "inherit".to_string(),
        actual_model,
        requested_reasoning_effort: None,
        actual_reasoning_effort,
        selection_reason: "invocation=inherit".to_string(),
        fallback_reason: None,
        escalation_count: 0,
        capability_warning,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn route_model(
    cfg: &B3Config,
    role_raw: &str,
    complexity: ComplexityLevel,
    risk: RiskTier,
    host: &str,
    spent_escalations: u8,
    requested_escalations: u8,
    available_models: Option<&[String]>,
    confirmed_model: Option<&str>,
) -> Result<ModelRouteDecision, String> {
    if let Some(c) = confirmed_model.map(str::trim).filter(|s| !s.is_empty()) {
        if has_control_chars(c) {
            return Err("confirmed model contains control characters".to_string());
        }
    }
    let role_k =
        canonical_role_key(role_raw).ok_or_else(|| format!("unknown model role '{role_raw}'"))?;
    let caps = host_capabilities(host);
    let escalation_limit = if cfg.models.auto_escalate {
        requested_escalations.min(cfg.models.max_escalations)
    } else {
        0
    };

    if cfg.models.routing == ModelRoutingMode::Native {
        let actual = confirmed_model
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "INHERITED".to_string());
        return Ok(ModelRouteDecision {
            role: role_k.to_string(),
            complexity: complexity.as_str().to_string(),
            risk: risk.as_str().to_string(),
            selected_tier: "inherited".to_string(),
            requested_model: "auto".to_string(),
            actual_model: actual,
            requested_reasoning_effort: None,
            actual_reasoning_effort: "INHERITED".to_string(),
            selection_reason: "routing=native".to_string(),
            fallback_reason: None,
            escalation_count: 0,
            capability_warning: None,
        });
    }

    let entries = cfg
        .models
        .hosts
        .get(&caps.host)
        .and_then(|h| h.roles.get(role_k))
        .or_else(|| cfg.models.roles.get(role_k))
        .cloned()
        .unwrap_or_else(|| vec!["auto".to_string()]);

    let effective_band = if risk >= RiskTier::High {
        ComplexityLevel::High
    } else {
        complexity
    };

    let base_idx = match cfg.models.routing {
        ModelRoutingMode::Fixed => 0,
        ModelRoutingMode::Adaptive => match (entries.len(), effective_band) {
            (0 | 1, _) => 0,
            (2, ComplexityLevel::Low | ComplexityLevel::Medium) => 0,
            (2, ComplexityLevel::High) => 1,
            (_, ComplexityLevel::Low) => 0,
            (_, ComplexityLevel::Medium) => 1,
            (_, ComplexityLevel::High) => entries.len() - 1,
        },
        ModelRoutingMode::Native => 0,
    };

    let mut target_idx = base_idx;
    let mut resolved_idx = base_idx;
    let (mut selected_tier, mut requested_model) =
        resolve_entry_model(&cfg.models, host, &entries[base_idx]);
    let model_available = |model: &String| {
        uses_native_model(model) || available_models.map_or(true, |models| models.contains(model))
    };
    let mut fallback_reason = None;
    let mut capability_warning = None;

    if let Some(avail) = available_models {
        if !uses_native_model(&requested_model) && !avail.contains(&requested_model) {
            match cfg.models.fallback {
                ModelFallback::Next => {
                    let mut found = None;
                    for alt_idx in (target_idx + 1..entries.len()).chain(0..target_idx) {
                        let (alt_tier, alt_model) =
                            resolve_entry_model(&cfg.models, host, &entries[alt_idx]);
                        if uses_native_model(&alt_model) || avail.contains(&alt_model) {
                            found = Some((alt_idx, alt_tier, alt_model));
                            break;
                        }
                    }
                    if let Some((alt_idx, alt_tier, alt_model)) = found {
                        if risk >= RiskTier::High {
                            capability_warning = Some(format!(
                                "CAPABILITY_WARNING: fallback to tier '{}' on {} risk task because '{}' was unavailable; verify capability",
                                alt_tier, risk.as_str(), requested_model
                            ));
                        }
                        fallback_reason = Some(format!(
                            "requested '{}' unavailable; used next entry {}",
                            requested_model,
                            alt_idx + 1
                        ));
                        target_idx = alt_idx;
                        resolved_idx = alt_idx;
                        selected_tier = alt_tier;
                        requested_model = alt_model;
                    } else {
                        if risk >= RiskTier::High {
                            capability_warning = Some(format!(
                                "CAPABILITY_WARNING: '{}' unavailable for {} risk task; falling back to native selection",
                                requested_model, risk.as_str()
                            ));
                        }
                        fallback_reason = Some(format!(
                            "requested '{}' unavailable; fell back to native auto",
                            requested_model
                        ));
                        selected_tier = "inherited".to_string();
                        requested_model = "auto".to_string();
                    }
                }
                ModelFallback::Native => {
                    if risk >= RiskTier::High {
                        capability_warning = Some(format!(
                            "CAPABILITY_WARNING: '{}' unavailable for {} risk task; native fallback used",
                            requested_model, risk.as_str()
                        ));
                    }
                    fallback_reason = Some(format!(
                        "requested '{}' unavailable; fallback=native",
                        requested_model
                    ));
                    selected_tier = "inherited".to_string();
                    requested_model = "auto".to_string();
                }
            }
        }
    }

    let can_switch_role = role_k == "main" || caps.subagent_select;
    let effort_for = |tier: &str| {
        cfg.models
            .hosts
            .get(&caps.host)
            .and_then(|h| h.reasoning.get(tier))
            .map(String::as_str)
            .filter(|&effort| effort != "inherit")
    };
    let spent_escalations = spent_escalations.min(escalation_limit);
    // The first available forward fallback already covers one previously spent step.
    // A fresh qualifying trigger can still advance beyond it.
    let covered = u8::from(resolved_idx > base_idx && spent_escalations > 0);
    let escalation_limit = escalation_limit - covered;
    let mut escalation_count = 0;
    for (idx, entry) in entries
        .iter()
        .enumerate()
        .skip(base_idx.max(resolved_idx) + 1)
    {
        if escalation_count == escalation_limit {
            break;
        }
        let (tier, model) = resolve_entry_model(&cfg.models, host, entry);
        let same_model = !can_switch_role
            || model == requested_model
            || (uses_native_model(&model) && uses_native_model(&requested_model));
        if !model_available(&model)
            || (same_model && effort_for(&tier) == effort_for(&selected_tier))
        {
            continue;
        }
        target_idx = idx;
        selected_tier = tier;
        requested_model = model;
        escalation_count += 1;
    }
    if escalation_count > 0 && fallback_reason.take().is_some() {
        capability_warning =
            capability_warning.map(|warning| format!("Before escalation: {warning}"));
    }
    if risk >= RiskTier::High && selected_tier == "economy" && capability_warning.is_none() {
        capability_warning = Some(
            "CAPABILITY_WARNING: HIGH/CRITICAL task mapped to an economy entry. Verify model capability before relying on the result"
                .to_string(),
        );
    }
    let mut selection_reason = if cfg.models.routing == ModelRoutingMode::Fixed {
        format!("routing=fixed;entry={}", target_idx + 1)
    } else if risk >= RiskTier::High {
        format!(
            "routing=adaptive;risk={};complexity={};entry={}/{}",
            risk.as_str(),
            complexity.as_str(),
            target_idx + 1,
            entries.len()
        )
    } else {
        format!(
            "routing=adaptive;complexity={};entry={}/{}",
            complexity.as_str(),
            target_idx + 1,
            entries.len()
        )
    };
    if escalation_count > 0 {
        selection_reason.push_str(&format!(";escalated={escalation_count}"));
    }
    if escalation_count < escalation_limit {
        selection_reason.push_str(";escalation_exhausted");
    }

    if !can_switch_role && !uses_native_model(&requested_model) {
        fallback_reason.get_or_insert_with(|| {
            format!(
                "host '{}' does not support switching role '{}' directly; native host inheritance applies",
                caps.host, role_k
            )
        });
    }

    let confirmed_model = confirmed_model.map(str::trim).filter(|s| !s.is_empty());
    let actual_model = if let Some(c) = confirmed_model {
        c.to_string()
    } else if uses_native_model(&requested_model) || !can_switch_role {
        "INHERITED".to_string()
    } else {
        "UNKNOWN".to_string()
    };

    let requested_reasoning_effort = effort_for(&selected_tier).map(str::to_owned);
    let opaque_model_effort = matches!(caps.host.as_str(), "cursor" | "antigravity")
        && !uses_native_model(&requested_model);
    let actual_reasoning_effort = if requested_reasoning_effort.is_some() || opaque_model_effort {
        "UNKNOWN"
    } else {
        "INHERITED"
    };
    if risk >= RiskTier::High
        && !uses_native_model(&requested_model)
        && confirmed_model != Some(requested_model.as_str())
    {
        let detail = if confirmed_model.is_some() {
            "confirmed model differs from the high-risk request"
        } else {
            "requested high-risk model remains unconfirmed"
        };
        capability_warning = Some(match capability_warning {
            Some(previous) => format!("{previous}. {detail}"),
            None => format!("CAPABILITY_WARNING: {detail}"),
        });
    }

    Ok(ModelRouteDecision {
        role: role_k.to_string(),
        complexity: complexity.as_str().to_string(),
        risk: risk.as_str().to_string(),
        selected_tier,
        requested_model,
        actual_model,
        requested_reasoning_effort,
        actual_reasoning_effort: actual_reasoning_effort.to_string(),
        selection_reason,
        fallback_reason,
        // Recomputing the route cannot refund already spent budget.
        escalation_count: (covered + escalation_count).max(spent_escalations),
        capability_warning,
    })
}

fn is_forbidden_governance_key(key: &str) -> bool {
    let low = key.trim().to_ascii_lowercase();
    low.starts_with("policy.")
        || matches!(
            low.as_str(),
            "auto_merge"
                | "auto_merge_max_risk"
                | "protected_paths"
                | "allow_protected_paths"
                | "allowed_target_branches"
                | "require_ci"
                | "require_review"
        )
}

fn parse_cli_value_for_key(key: &str, raw: &str) -> Result<TomlValue, String> {
    let k = key.trim();
    let v = raw.trim();
    if is_forbidden_governance_key(k) {
        return Err(format!(
            "CONFIG_FORBIDDEN: '{k}' belongs to governance policy (.b3/policy.toml) and cannot be modified via b3 config set"
        ));
    }
    match k {
        "models.routing" => {
            ModelRoutingMode::parse(v).ok_or_else(|| format!("invalid models.routing '{v}'"))?;
            Ok(TomlValue::Str(v.to_ascii_lowercase()))
        }
        "models.fallback" => {
            ModelFallback::parse(v).ok_or_else(|| format!("invalid models.fallback '{v}'"))?;
            Ok(TomlValue::Str(v.to_ascii_lowercase()))
        }
        "models.auto_escalate" | "planning.clarification_gate" | "hooks.enabled" => {
            let b = v
                .to_ascii_lowercase()
                .parse::<bool>()
                .map_err(|_| format!("invalid boolean '{v}' for {k}"))?;
            Ok(TomlValue::Bool(b))
        }
        "hooks.mode" => {
            let m = HookMode::parse(v).map_err(|e| e.message)?;
            Ok(TomlValue::Str(m.as_str().to_string()))
        }
        "context.mode" => {
            let m = ContextMode::parse(v)?;
            Ok(TomlValue::Str(m.as_str().to_string()))
        }
        "context.packet_max_bytes" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (MIN_PACKET_MAX_BYTES as i64..=MAX_PACKET_MAX_BYTES as i64).contains(n))
                .ok_or_else(|| {
                    format!(
                        "invalid integer ({MIN_PACKET_MAX_BYTES}-{MAX_PACKET_MAX_BYTES}) '{v}' for {k}"
                    )
                })?;
            Ok(TomlValue::Int(n))
        }
        "models.max_escalations" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (0..=2).contains(n))
                .ok_or_else(|| format!("invalid integer (0-2) '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        "planning.understanding_threshold" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| format!("invalid integer (1-100) '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        "parallel.max_concurrency" => match MaxConcurrency::parse_str(v) {
            Some(MaxConcurrency::Auto) => Ok(TomlValue::Str("auto".to_string())),
            Some(MaxConcurrency::Fixed(n)) => Ok(TomlValue::Int(n as i64)),
            None => Err(format!(
                "invalid max_concurrency '{v}' (expected auto or 1-64)"
            )),
        },
        "parallel.execution_mode" => {
            ExecutionMode::parse(v)
                .ok_or_else(|| format!("invalid parallel.execution_mode '{v}'"))?;
            Ok(TomlValue::Str(v.to_ascii_lowercase()))
        }
        "review.bugbot" => {
            let mode = ReviewBugbotMode::parse(v).ok_or_else(|| {
                format!("invalid review.bugbot '{v}' (expected off|auto|required)")
            })?;
            Ok(TomlValue::Str(mode.as_str().to_string()))
        }
        "review.max_iterations" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (1..=20).contains(n))
                .ok_or_else(|| format!("invalid integer (1-20) '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        "review.max_loc_per_unit" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (100..=50_000).contains(n))
                .ok_or_else(|| format!("invalid integer (100-50000) '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        "review.max_files_per_unit" => {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| (5..=1000).contains(n))
                .ok_or_else(|| format!("invalid integer (5-1000) '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        s if s.starts_with("review.sizing.")
            && matches!(
                s.strip_prefix("review.sizing."),
                Some(
                    "xs_max_loc"
                        | "xs_max_files"
                        | "s_max_loc"
                        | "s_max_files"
                        | "m_max_loc"
                        | "m_max_files"
                        | "l_max_loc"
                        | "l_max_files"
                        | "xl_max_loc"
                        | "xl_max_files"
                )
            ) =>
        {
            let n = v
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("invalid positive integer '{v}' for {k}"))?;
            Ok(TomlValue::Int(n))
        }
        "models.tiers.economy" | "models.tiers.balanced" | "models.tiers.advanced" => {
            let clean = validate_tier_value(v)?;
            Ok(TomlValue::Str(clean))
        }
        s if s.starts_with("models.roles.") => {
            let r = &s["models.roles.".len()..];
            if canonical_role_key(r).is_none() {
                return Err(format!("unknown role key '{k}'"));
            }
            parse_role_array_arg(v)
        }
        s if s.starts_with("models.hosts.") => {
            let rest = &s["models.hosts.".len()..];
            if let Some((host, sub)) = rest.split_once(".roles.") {
                if host.trim().is_empty() || canonical_role_key(sub).is_none() {
                    return Err(format!("invalid host role key '{k}'"));
                }
                parse_role_array_arg(v)
            } else if let Some((host, tier)) = rest.split_once(".reasoning.") {
                if host.trim().is_empty() || !matches!(tier, "economy" | "balanced" | "advanced") {
                    return Err(format!("invalid host reasoning key '{k}'"));
                }
                Ok(TomlValue::Str(validate_reasoning_effort(
                    &canonical_host_key(host),
                    v,
                )?))
            } else if let Some((host, tier)) = rest.split_once('.') {
                if host.trim().is_empty() || !matches!(tier, "economy" | "balanced" | "advanced") {
                    return Err(format!("invalid host tier key '{k}'"));
                }
                Ok(TomlValue::Str(validate_tier_value(v)?))
            } else {
                Err(format!("invalid config key '{k}'"))
            }
        }
        _ => Err(format!("unknown config key '{k}'")),
    }
}

fn canonicalize_config_key(key: &str) -> Result<String, String> {
    let trimmed = key.trim();
    if let Some(r) = trimmed.strip_prefix("models.roles.") {
        let Some(canon_r) = canonical_role_key(r) else {
            return Err(format!("unknown role key '{trimmed}'"));
        };
        return Ok(format!("models.roles.{canon_r}"));
    }
    if let Some(rest) = trimmed.strip_prefix("models.hosts.") {
        if let Some((host, sub)) = rest.split_once(".roles.") {
            if host.trim().is_empty() {
                return Err(format!("invalid host role key '{trimmed}'"));
            }
            let Some(canon_r) = canonical_role_key(sub) else {
                return Err(format!("invalid host role key '{trimmed}'"));
            };
            let canon_h = canonical_host_key(host);
            return Ok(format!("models.hosts.{canon_h}.roles.{canon_r}"));
        }
        if let Some((host, tier)) = rest.split_once(".reasoning.") {
            if host.trim().is_empty() || !matches!(tier, "economy" | "balanced" | "advanced") {
                return Err(format!("invalid host reasoning key '{trimmed}'"));
            }
            return Ok(format!(
                "models.hosts.{}.reasoning.{tier}",
                canonical_host_key(host)
            ));
        }
        if let Some((host, tier)) = rest.split_once('.') {
            if host.trim().is_empty() || !matches!(tier, "economy" | "balanced" | "advanced") {
                return Err(format!("invalid host tier key '{trimmed}'"));
            }
            let canon_h = canonical_host_key(host);
            return Ok(format!("models.hosts.{canon_h}.{tier}"));
        }
        return Err(format!("invalid config key '{trimmed}'"));
    }
    Ok(trimmed.to_string())
}

fn parse_role_array_arg(v: &str) -> Result<TomlValue, String> {
    let trimmed = v.trim();
    if trimmed.starts_with('[') {
        let doc = parse_toml_strict(&format!("items = {trimmed}\n"))
            .map_err(|e| format!("invalid TOML array '{trimmed}': {e}"))?;
        let Some(TomlValue::Array(arr)) = doc.get("", "items").cloned() else {
            return Err("expected string array".to_string());
        };
        let list = validate_role_list(&arr)?;
        return Ok(TomlValue::Array(
            list.into_iter().map(TomlValue::Str).collect(),
        ));
    }
    let parts: Vec<String> = trimmed
        .split(',')
        .map(|p| p.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err("role preference must contain 1 to 3 entries".to_string());
    }
    for p in &parts {
        validate_tier_value(p)?;
    }
    Ok(TomlValue::Array(
        parts.into_iter().map(TomlValue::Str).collect(),
    ))
}

fn get_effective_key_value(cfg: &B3Config, key: &str) -> Option<TomlValue> {
    match key.trim() {
        "models.routing" => Some(TomlValue::Str(cfg.models.routing.as_str().to_string())),
        "models.auto_escalate" => Some(TomlValue::Bool(cfg.models.auto_escalate)),
        "models.max_escalations" => Some(TomlValue::Int(cfg.models.max_escalations as i64)),
        "models.fallback" => Some(TomlValue::Str(cfg.models.fallback.as_str().to_string())),
        "models.tiers.economy" => Some(TomlValue::Str(cfg.models.tiers.economy.clone())),
        "models.tiers.balanced" => Some(TomlValue::Str(cfg.models.tiers.balanced.clone())),
        "models.tiers.advanced" => Some(TomlValue::Str(cfg.models.tiers.advanced.clone())),
        "planning.clarification_gate" => Some(TomlValue::Bool(cfg.planning.clarification_gate)),
        "planning.understanding_threshold" => {
            Some(TomlValue::Int(cfg.planning.understanding_threshold as i64))
        }
        "parallel.max_concurrency" => match cfg.parallel.max_concurrency {
            MaxConcurrency::Auto => Some(TomlValue::Str("auto".to_string())),
            MaxConcurrency::Fixed(n) => Some(TomlValue::Int(n as i64)),
        },
        "parallel.execution_mode" => Some(TomlValue::Str(
            cfg.parallel.execution_mode.as_str().to_string(),
        )),
        "review.bugbot" => Some(TomlValue::Str(cfg.review.bugbot.as_str().to_string())),
        "review.max_iterations" => Some(TomlValue::Int(cfg.review.max_iterations as i64)),
        "review.max_loc_per_unit" => Some(TomlValue::Int(cfg.review.max_loc_per_unit as i64)),
        "review.max_files_per_unit" => Some(TomlValue::Int(cfg.review.max_files_per_unit as i64)),
        "review.sizing.xs_max_loc" => Some(TomlValue::Int(cfg.review.sizing.xs_max_loc as i64)),
        "review.sizing.xs_max_files" => Some(TomlValue::Int(cfg.review.sizing.xs_max_files as i64)),
        "review.sizing.s_max_loc" => Some(TomlValue::Int(cfg.review.sizing.s_max_loc as i64)),
        "review.sizing.s_max_files" => Some(TomlValue::Int(cfg.review.sizing.s_max_files as i64)),
        "review.sizing.m_max_loc" => Some(TomlValue::Int(cfg.review.sizing.m_max_loc as i64)),
        "review.sizing.m_max_files" => Some(TomlValue::Int(cfg.review.sizing.m_max_files as i64)),
        "review.sizing.l_max_loc" => Some(TomlValue::Int(cfg.review.sizing.l_max_loc as i64)),
        "review.sizing.l_max_files" => Some(TomlValue::Int(cfg.review.sizing.l_max_files as i64)),
        "review.sizing.xl_max_loc" => Some(TomlValue::Int(cfg.review.sizing.xl_max_loc as i64)),
        "review.sizing.xl_max_files" => Some(TomlValue::Int(cfg.review.sizing.xl_max_files as i64)),
        "hooks.enabled" => Some(TomlValue::Bool(cfg.hooks.enabled)),
        "hooks.mode" => Some(TomlValue::Str(cfg.hooks.mode.as_str().to_string())),
        "context.mode" => Some(TomlValue::Str(cfg.context.mode.as_str().to_string())),
        "context.packet_max_bytes" => Some(TomlValue::Int(cfg.context.packet_max_bytes as i64)),
        k if k.starts_with("models.roles.") => {
            let role = canonical_role_key(&k["models.roles.".len()..])?;
            cfg.models
                .roles
                .get(role)
                .map(|list| TomlValue::Array(list.iter().cloned().map(TomlValue::Str).collect()))
        }
        k if k.starts_with("models.hosts.") => {
            let rest = &k["models.hosts.".len()..];
            if let Some((host, sub)) = rest.split_once(".roles.") {
                if host.trim().is_empty() {
                    return None;
                }
                let role = canonical_role_key(sub)?;
                cfg.models
                    .hosts
                    .get(&canonical_host_key(host))
                    .and_then(|h| h.roles.get(role))
                    .map(|list| {
                        TomlValue::Array(list.iter().cloned().map(TomlValue::Str).collect())
                    })
            } else if let Some((host, suffix)) = rest.split_once('.') {
                if host.trim().is_empty() {
                    return None;
                }
                let overrides = cfg.models.hosts.get(&canonical_host_key(host))?;
                let value = if let Some(tier) = suffix.strip_prefix("reasoning.") {
                    overrides.reasoning.get(tier)
                } else {
                    overrides.tiers.get(suffix)
                };
                value.cloned().map(TomlValue::Str)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn canonical_dot_keys(cfg: &B3Config) -> Vec<String> {
    let mut keys: Vec<String> = STATIC_SCALAR_KEYS[..7]
        .iter()
        .map(|k| (*k).to_string())
        .collect();
    for r in cfg.models.roles.keys() {
        keys.push(format!("models.roles.{r}"));
    }
    for (h, ov) in &cfg.models.hosts {
        for t in ov.tiers.keys() {
            keys.push(format!("models.hosts.{h}.{t}"));
        }
        for t in ov.reasoning.keys() {
            keys.push(format!("models.hosts.{h}.reasoning.{t}"));
        }
        for r in ov.roles.keys() {
            keys.push(format!("models.hosts.{h}.roles.{r}"));
        }
    }
    keys.extend(STATIC_SCALAR_KEYS[7..].iter().map(|k| (*k).to_string()));
    keys
}

fn split_dot_key_for_toml(key: &str) -> Result<(String, String), String> {
    let trimmed = key.trim();
    let Some((tbl, field)) = trimmed.rsplit_once('.') else {
        return Err(format!(
            "expected dotted key <section>.<field>, got '{key}'"
        ));
    };
    Ok((tbl.to_string(), field.to_string()))
}

fn toml_val_to_json(val: &TomlValue) -> JsonValue {
    match val {
        TomlValue::Str(s) => JsonValue::String(s.clone()),
        TomlValue::Bool(b) => JsonValue::Bool(*b),
        TomlValue::Int(n) => JsonValue::num_i64(*n),
        TomlValue::Array(arr) => JsonValue::Array(arr.iter().map(toml_val_to_json).collect()),
    }
}

fn load_personal_config_template() -> String {
    DEFAULT_CONFIG_TEMPLATE.replace("\r\n", "\n")
}

fn load_project_config_template(repo_root: &Path) -> String {
    let p = repo_root.join("config").join("config.example.toml");
    let raw = if p.is_file() && !path_has_reparse(&p) {
        read_file_bounded(&p, MAX_TOML_BYTES, "config template")
            .unwrap_or_else(|_| DEFAULT_CONFIG_TEMPLATE.to_string())
    } else {
        DEFAULT_CONFIG_TEMPLATE.to_string()
    };
    let norm = raw.replace("\r\n", "\n");
    let mut out = String::with_capacity(norm.len());
    let mut in_hooks = false;
    for line in norm.lines() {
        let trimmed = line.trim();
        if trimmed == "[hooks]" {
            in_hooks = true;
            out.push_str(
                "# [hooks] is resolved from personal config, B3_HOOK_MODE, and CLI only.\n",
            );
            continue;
        }
        if in_hooks && trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_hooks = false;
        }
        if !in_hooks {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

// Serialize all B3 configuration mutations in a canonical destination directory.
// A directory-scoped sidecar is conservative (distinct custom filenames in the
// same directory also serialize) and avoids case/short-name aliases of config
// filenames. Never reclaim an existing sidecar: an interrupted writer is an
// explicit, bounded failure until the owner has confirmed it is safe to remove.
const CONFIG_WRITE_LOCK: &str = ".b3-config.write-lock";

#[derive(Default)]
struct CreatedConfigDirs(Vec<PathBuf>);

impl Drop for CreatedConfigDirs {
    fn drop(&mut self) {
        // Only remove directories we actually created, after every lock in
        // this transaction has been released. Never remove contents.
        for dir in self.0.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
    }
}

pub(crate) struct ConfigMutationGuard {
    path: PathBuf,
    token: String,
    _created_dirs: std::sync::Arc<CreatedConfigDirs>,
}

impl Drop for ConfigMutationGuard {
    fn drop(&mut self) {
        if crate::fs::read_small_nonlink_file(&self.path).as_deref() == Some(&self.token) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

// An optional layer behind a plain file cannot be a cooperating writer's
// destination. Inspect from root to leaf; an ambiguous stat, link, special
// file or genuinely absent directory is not proof of such obstruction.
fn optional_config_has_regular_file_ancestor(path: &Path) -> bool {
    let ancestors: Vec<_> = path.ancestors().skip(1).collect();
    for ancestor in ancestors.into_iter().rev() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if !is_reparse_or_symlink_meta(&meta) => {
                if meta.is_file() {
                    return true;
                }
                if !meta.is_dir() {
                    return false;
                }
            }
            _ => return false,
        }
    }
    false
}

#[derive(Debug)]
enum ConfigLockAttemptError {
    DirectoryDisappeared(B3Error),
    Fatal(B3Error),
}

impl ConfigLockAttemptError {
    fn directory_io(error: std::io::Error, diagnostic: B3Error) -> Self {
        if error.kind() == ErrorKind::NotFound {
            Self::DirectoryDisappeared(diagnostic)
        } else {
            Self::Fatal(diagnostic)
        }
    }
}

impl From<B3Error> for ConfigLockAttemptError {
    fn from(error: B3Error) -> Self {
        Self::Fatal(error)
    }
}

fn config_mutation_lock_path(
    dest: &Path,
    created: &mut CreatedConfigDirs,
) -> Result<PathBuf, ConfigLockAttemptError> {
    if dest
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(CONFIG_WRITE_LOCK))
    {
        return Err(ConfigLockAttemptError::Fatal(fail(
            "CONFIG_FAIL: config path is reserved for the write lock",
            1,
        )));
    }
    if path_has_reparse(dest) {
        return Err(ConfigLockAttemptError::Fatal(fail(
            format!(
                "CONFIG_FAIL: refusing symlink/reparse config path at {}",
                dest.display()
            ),
            1,
        )));
    }
    let parent = dest
        .parent()
        .ok_or_else(|| fail("CONFIG_FAIL: configuration has no parent directory", 1))?;
    // Track each successful directory creation individually. Existing
    // directories and other writers' concurrent creations are not ours.
    let missing: Vec<_> = parent.ancestors().take_while(|p| !p.is_dir()).collect();
    for dir in missing.into_iter().rev() {
        if path_has_reparse(dir) {
            return Err(ConfigLockAttemptError::Fatal(fail(
                format!(
                    "CONFIG_FAIL: refusing symlink/reparse config directory {}",
                    dir.display()
                ),
                1,
            )));
        }
        match fs::create_dir(dir) {
            Ok(()) => created.0.push(dir.to_path_buf()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                // The creator may remove the directory between create_dir
                // returning AlreadyExists and our recheck. Only a concrete
                // NotFound recheck is a retry; reject files and unsafe links.
                match fs::symlink_metadata(dir) {
                    Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => {}
                    Err(recheck) => {
                        let diagnostic = fail(
                            format!(
                                "CONFIG_FAIL: cannot inspect config directory {}: {recheck}",
                                dir.display()
                            ),
                            1,
                        );
                        return Err(ConfigLockAttemptError::directory_io(recheck, diagnostic));
                    }
                    Ok(_) => {
                        return Err(ConfigLockAttemptError::Fatal(fail(
                            format!("CONFIG_FAIL: cannot create {}: {e}", dir.display()),
                            1,
                        )));
                    }
                }
            }
            Err(e) => {
                let diagnostic = fail(
                    format!("CONFIG_FAIL: cannot create {}: {e}", dir.display()),
                    1,
                );
                return Err(ConfigLockAttemptError::directory_io(e, diagnostic));
            }
        }
    }
    if path_has_reparse(dest) {
        return Err(ConfigLockAttemptError::Fatal(fail(
            format!(
                "CONFIG_FAIL: refusing symlink/reparse config path at {}",
                dest.display()
            ),
            1,
        )));
    }
    let canonical = fs::canonicalize(parent).map_err(|e| {
        let diagnostic = fail(
            format!(
                "CONFIG_FAIL: cannot resolve config directory {}: {e}",
                parent.display()
            ),
            1,
        );
        ConfigLockAttemptError::directory_io(e, diagnostic)
    })?;
    #[cfg(windows)]
    let canonical = PathBuf::from(crate::fs::normalize_abs_path_str(&canonical));
    Ok(canonical.join(CONFIG_WRITE_LOCK))
}

impl ConfigMutationGuard {
    fn acquire(
        path: PathBuf,
        created_dirs: std::sync::Arc<CreatedConfigDirs>,
    ) -> Result<Self, ConfigLockAttemptError> {
        Self::acquire_with_probes(
            path,
            created_dirs,
            |leaf| fs::symlink_metadata(leaf),
            path_has_reparse,
        )
    }

    fn acquire_with_probes(
        path: PathBuf,
        created_dirs: std::sync::Arc<CreatedConfigDirs>,
        mut inspect_leaf: impl FnMut(&Path) -> std::io::Result<fs::Metadata>,
        mut unsafe_ancestors: impl FnMut(&Path) -> bool,
    ) -> Result<Self, ConfigLockAttemptError> {
        let path_ref = &path;
        let parent = path_ref
            .parent()
            .ok_or_else(|| fail("CONFIG_FAIL: config write lock has no parent directory", 1))?;
        let token = format!(
            "{}-{}\n",
            crate::fs::next_tmp_suffix(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        for _ in 0..200 {
            match inspect_leaf(path_ref) {
                Ok(m) if !m.is_file() || is_reparse_or_symlink_meta(&m) => {
                    return Err(ConfigLockAttemptError::Fatal(fail(
                        format!("CONFIG_FAIL: unsafe config write lock {}", path.display()),
                        1,
                    )));
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                #[cfg(windows)]
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    // A removed lock may still be DELETE_PENDING on Windows.
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    continue;
                }
                Err(e) => {
                    return Err(ConfigLockAttemptError::Fatal(fail(
                        format!(
                            "CONFIG_FAIL: cannot inspect config write lock {}: {e}",
                            path.display()
                        ),
                        1,
                    )));
                }
            }
            // The typed metadata check above already validated the lock
            // leaf. A concurrent unlink can make another Windows leaf stat
            // temporarily return PermissionDenied; the bool path guard
            // would misclassify that contention as an unsafe link. Keep
            // the full fail-closed check on the parent and its ancestors.
            // create_new never opens an existing (or replacement) leaf.
            if unsafe_ancestors(parent) {
                return Err(ConfigLockAttemptError::Fatal(fail(
                    format!("CONFIG_FAIL: unsafe config write lock {}", path.display()),
                    1,
                )));
            }
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path_ref)
            {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(token.as_bytes()) {
                        drop(f);
                        let _ = fs::remove_file(path_ref);
                        return Err(ConfigLockAttemptError::Fatal(fail(
                            format!(
                                "CONFIG_FAIL: cannot write config lock {}: {e}",
                                path.display()
                            ),
                            1,
                        )));
                    }
                    return Ok(Self {
                        path,
                        token,
                        _created_dirs: created_dirs,
                    });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                #[cfg(windows)]
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {}
                Err(e) => {
                    let diagnostic = fail(
                        format!(
                            "CONFIG_FAIL: cannot acquire config lock {}: {e}",
                            path.display()
                        ),
                        1,
                    );
                    return Err(ConfigLockAttemptError::directory_io(e, diagnostic));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        Err(ConfigLockAttemptError::Fatal(fail(
            format!(
                "CONFIG_FAIL: config write lock held at {}; wait for the active command or remove it manually only after confirming no B3 writer is running",
                path.display()
            ),
            1,
        )))
    }
}

/// Acquire all involved configuration directory locks in one canonical order.
/// Return guards to the caller so they span existence/read, validation, edit
/// and the final write. Dry-run callers never acquire these locks.
pub(crate) fn acquire_config_mutation_locks(
    targets: &[&Path],
) -> Result<Vec<ConfigMutationGuard>, B3Error> {
    // A cooperating writer may remove its validation-only directories
    // between preparation and acquisition. Rebuild the entire ordered
    // lock set after that specific IO failure, never after contention or
    // a permission/unsafe-path error. Each failed attempt drops its guards
    // and owned empty directories before the next attempt.
    const MAX_ATTEMPTS: usize = 4;
    for attempt in 1..=MAX_ATTEMPTS {
        match acquire_config_mutation_locks_once(targets) {
            Ok(locks) => return Ok(locks),
            Err(ConfigLockAttemptError::DirectoryDisappeared(error)) if attempt == MAX_ATTEMPTS => {
                return Err(error);
            }
            Err(ConfigLockAttemptError::DirectoryDisappeared(_)) => {}
            Err(ConfigLockAttemptError::Fatal(error)) => return Err(error),
        }
    }
    unreachable!("bounded acquisition loop always returns on last attempt")
}

fn acquire_config_mutation_locks_once(
    targets: &[&Path],
) -> Result<Vec<ConfigMutationGuard>, ConfigLockAttemptError> {
    let mut created = CreatedConfigDirs::default();
    let mut paths = targets
        .iter()
        .map(|path| config_mutation_lock_path(path, &mut created))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    paths.dedup();
    let created = std::sync::Arc::new(created);
    paths
        .into_iter()
        .map(|path| ConfigMutationGuard::acquire(path, created.clone()))
        .collect()
}

fn write_config_new_safe<F>(
    dest: &Path,
    load_body: F,
    force: bool,
    dry_run: bool,
    project: bool,
) -> Result<(String, i32), B3Error>
where
    F: FnOnce() -> String,
{
    if path_has_reparse(dest) {
        return Err(fail(
            format!(
                "CONFIG_FAIL: refusing symlink/reparse path at {}",
                dest.display()
            ),
            1,
        ));
    }
    if dry_run {
        if dest.exists() && !force {
            return Ok((format!("kept: {} (already exists)", dest.display()), 0));
        }
        return Ok((format!("dry-run: would initialize {}", dest.display()), 0));
    }
    let _locks = acquire_config_mutation_locks(&[dest])?;
    if project {
        check_project_config_not_git_tracked(dest, "project config")
            .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
    }
    if path_has_reparse(dest) {
        return Err(fail(
            format!(
                "CONFIG_FAIL: refusing symlink/reparse path at {}",
                dest.display()
            ),
            1,
        ));
    }
    if dest.exists() && !force {
        return Ok((format!("kept: {} (already exists)", dest.display()), 0));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            fail(
                format!("CONFIG_FAIL: cannot create {}: {e}", parent.display()),
                1,
            )
        })?;
    }
    let lf = load_body().replace("\r\n", "\n");
    if force {
        write_atomic_lf(dest, &lf)?;
        return Ok((format!("initialized: {}", dest.display()), 0));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| {
            fail(
                format!("CONFIG_FAIL: cannot create {}: {e}", dest.display()),
                1,
            )
        })?;
    if let Err(e) = file.write_all(lf.as_bytes()).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(dest);
        return Err(fail(
            format!(
                "CONFIG_FAIL: write or flush failed for {}: {e}",
                dest.display()
            ),
            1,
        ));
    }
    Ok((format!("initialized: {}", dest.display()), 0))
}

/// CLI entrypoint for `b3 config <show|get|set|validate|init>`.
#[allow(clippy::too_many_arguments)]
pub fn run_config_cli(
    action: &str,
    repo_root_raw: Option<&str>,
    user_home_raw: Option<&str>,
    scope: Option<&str>,
    key: Option<&str>,
    value: Option<&str>,
    sources_flag: bool,
    json_flag: bool,
    dry_run: bool,
    force: bool,
    overrides: &[(String, String)],
    route_role: Option<&str>,
    route_complexity: Option<&str>,
    route_risk: Option<&str>,
    route_host: Option<&str>,
    route_escalations: u8,
    route_trigger: Option<&str>,
    route_available: Option<&str>,
    route_confirmed: Option<&str>,
    route_confirmed_effort: Option<&str>,
    route_inherit: bool,
    route_run_id: Option<&str>,
    route_namespace: Option<&str>,
) -> Result<(String, i32), B3Error> {
    let repo_root = match repo_root_raw {
        Some(r) if !r.trim().is_empty() => Some(normalize_repo_root(r)?),
        _ => std::env::current_dir()
            .ok()
            .and_then(|d| normalize_repo_root(&d.to_string_lossy()).ok())
            .and_then(|d| {
                // R4: Check `.b3`/`.git` and enclosing Git top-level BEFORE `AGENTS.md` so
                // monorepo subdirs containing directory-local `AGENTS.md` resolve `<repo>/.b3/config.toml`.
                if d.join(".git").exists() {
                    Some(d)
                } else if d.join(".b3").is_dir() {
                    let marker = d.join(".b3");
                    // Validation-only directories can remain empty after
                    // cooperative lock handoff. An empty, safe marker alone
                    // must not shadow a distinct verified enclosing Git root.
                    // Preserve nonempty or ambiguous markers and standalone
                    // scopes; explicit --repo-root never enters this branch.
                    let plain_empty = !path_has_reparse(&marker)
                        && fs::symlink_metadata(&marker)
                            .is_ok_and(|meta| meta.is_dir() && !is_reparse_or_symlink_meta(&meta))
                        && fs::read_dir(&marker).is_ok_and(|mut entries| entries.next().is_none());
                    if plain_empty {
                        if let Some(enclosing) =
                            crate::git::find_git_top_level_pure_fs(&d).filter(|root| {
                                root != &d
                                    && d.starts_with(root)
                                    && crate::git::resolve_verified_git_common_dir_pure_fs(root)
                                        .is_some()
                            })
                        {
                            return Some(enclosing);
                        }
                    }
                    Some(d)
                } else {
                    crate::git::find_git_top_level_pure_fs(&d)
                        .or_else(|| d.join("AGENTS.md").is_file().then_some(d))
                }
            }),
    };
    let user_home_pb = user_home_raw
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let user_home_ref = user_home_pb.as_deref();

    match action {
        "show" => {
            let resolved = resolve_config(repo_root.as_deref(), user_home_ref, overrides);
            let keys = canonical_dot_keys(&resolved.config);
            if json_flag {
                let mut pairs = vec![
                    (
                        "personal_path".to_string(),
                        JsonValue::String(resolved.personal_path.display().to_string()),
                    ),
                    (
                        "project_path".to_string(),
                        resolved
                            .project_path
                            .as_ref()
                            .map(|p| JsonValue::String(p.display().to_string()))
                            .unwrap_or(JsonValue::Null),
                    ),
                    (
                        "files_read".to_string(),
                        JsonValue::num_u64(resolved.files_read as u64),
                    ),
                    (
                        "warnings".to_string(),
                        JsonValue::Array(
                            resolved
                                .warnings
                                .iter()
                                .cloned()
                                .map(JsonValue::String)
                                .collect(),
                        ),
                    ),
                ];
                let mut values_obj = Vec::new();
                let mut sources_obj = Vec::new();
                for k in &keys {
                    if let Some(v) = get_effective_key_value(&resolved.config, k) {
                        values_obj.push((k.clone(), toml_val_to_json(&v)));
                    }
                    let src = resolved
                        .sources
                        .get(k)
                        .copied()
                        .unwrap_or(ConfigSource::Default);
                    sources_obj.push((k.clone(), JsonValue::String(src.as_str().to_string())));
                }
                pairs.push(("values".to_string(), JsonValue::Object(values_obj)));
                if sources_flag {
                    pairs.push(("sources".to_string(), JsonValue::Object(sources_obj)));
                }
                return Ok((JsonValue::Object(pairs).to_json_pretty(), 0));
            }
            let mut out = Vec::new();
            out.push(format!(
                "personal_config: {}",
                resolved.personal_path.display()
            ));
            if let Some(ref pp) = resolved.project_path {
                out.push(format!("project_config: {}", pp.display()));
            }
            for w in &resolved.warnings {
                out.push(format!("warning: {w}"));
            }
            for k in &keys {
                if let Some(v) = get_effective_key_value(&resolved.config, k) {
                    let rendered = format_toml_value(&v);
                    if sources_flag {
                        let src = resolved
                            .sources
                            .get(k)
                            .copied()
                            .unwrap_or(ConfigSource::Default);
                        out.push(format!("{k} = {rendered}  # source={}", src.as_str()));
                    } else {
                        out.push(format!("{k} = {rendered}"));
                    }
                }
            }
            Ok((out.join("\n"), 0))
        }
        "get" => {
            let resolved = resolve_config(repo_root.as_deref(), user_home_ref, overrides);
            if let Some(role) = route_role {
                let comp = ComplexityLevel::parse(route_complexity.unwrap_or("medium"))
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                let risk = RiskTier::parse(route_risk.unwrap_or("LOW"))
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                let host = route_host.unwrap_or("generic");
                let matched_run_context = if !route_inherit {
                    if let (Some(ns), Some(rid)) = (route_namespace, route_run_id) {
                        let ns_t = ns.trim();
                        let rid_t = rid.trim();
                        if !matches!(ns_t, "ship" | "research-ship") {
                            return Err(fail(
                                format!(
                                    "CONFIG_FAIL: invalid --namespace '{ns_t}' (expected ship or research-ship)"
                                ),
                                1,
                            ));
                        }
                        if !crate::guard::paths::valid_run_id(rid_t) {
                            return Err(fail(
                                format!("CONFIG_FAIL: invalid --run-id '{rid_t}'"),
                                1,
                            ));
                        }
                        let explicit_root = repo_root_raw.is_some_and(|raw| !raw.trim().is_empty());
                        // In ordinary config mode, local .b3/AGENTS markers are
                        // valid preference scopes. A run-context route instead
                        // needs verified implicit Git topology, not just a
                        // marker (nor a fall-through past a malformed marker).
                        let verified_implicit_root = if explicit_root {
                            None
                        } else {
                            std::env::current_dir().ok().and_then(|cwd| {
                                let candidate =
                                    crate::git::find_git_top_level_pure_fs(&cwd).unwrap_or(cwd);
                                crate::git::resolve_verified_git_common_dir_pure_fs(&candidate)
                                    .map(|_| candidate)
                            })
                        };
                        let rr = if explicit_root {
                            repo_root.as_deref()
                        } else {
                            verified_implicit_root.as_deref()
                        }.ok_or_else(|| {
                            fail(
                                "CONFIG_FAIL: --run-id/--namespace requires a Git repository or explicit --repo-root",
                                1,
                            )
                        })?;
                        let active = crate::guard::runs::run_invocation_inherit_for_context(
                            rr, ns_t, rid_t,
                        )?;
                        active.then(|| (ns_t.to_string(), rid_t.to_string()))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(cm) = route_confirmed.map(str::trim).filter(|s| !s.is_empty()) {
                    if has_control_chars(cm) {
                        return Err(fail(
                            "CONFIG_FAIL: confirmed model contains control characters",
                            1,
                        ));
                    }
                }
                let mut dec = if route_inherit || matched_run_context.is_some() {
                    let personal = resolve_personal_config(user_home_ref);
                    let mut d = route_model_inherit(
                        role,
                        comp,
                        risk,
                        host,
                        route_confirmed,
                        Some(&personal.config),
                        repo_root.as_deref(),
                        user_home_ref,
                    )
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                    if let Some((ns, rid)) = matched_run_context {
                        d.selection_reason = format!("invocation=inherit;ns={ns};run={rid}");
                    }
                    d
                } else {
                    let eff_escalations = if let Some(tr_raw) = route_trigger {
                        let tr = EscalationTrigger::parse(tr_raw)
                            .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                        let (ok, _) = evaluate_escalation(
                            &resolved.config.models,
                            role,
                            host,
                            route_escalations,
                            tr,
                        );
                        if ok {
                            route_escalations
                                .saturating_add(1)
                                .min(resolved.config.models.max_escalations)
                        } else {
                            route_escalations.min(resolved.config.models.max_escalations)
                        }
                    } else {
                        route_escalations
                    };
                    let avail_vec: Option<Vec<String>> = route_available.map(|csv| {
                        // Host identifiers can include comma-separated options in brackets.
                        let mut bracket_depth = 0usize;
                        csv.split(|c| {
                            match c {
                                '[' => bracket_depth += 1,
                                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                                _ => {}
                            }
                            c == ',' && bracket_depth == 0
                        })
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                    });
                    route_model(
                        &resolved.config,
                        role,
                        comp,
                        risk,
                        host,
                        route_escalations,
                        eff_escalations,
                        avail_vec.as_deref(),
                        route_confirmed,
                    )
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?
                };
                let confirmed_effort = route_confirmed_effort
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let Some(effort) = confirmed_effort {
                    if has_control_chars(effort) {
                        return Err(fail(
                            "CONFIG_FAIL: confirmed effort contains control characters",
                            1,
                        ));
                    }
                    dec.actual_reasoning_effort = effort.to_string();
                }
                if risk >= RiskTier::High
                    && dec
                        .requested_reasoning_effort
                        .as_deref()
                        .is_some_and(|request| confirmed_effort != Some(request))
                {
                    let detail = if confirmed_effort.is_some() {
                        "confirmed reasoning effort differs from the high-risk request"
                    } else {
                        "requested high-risk reasoning effort remains unconfirmed"
                    };
                    dec.capability_warning = Some(match dec.capability_warning {
                        Some(previous) => format!("{previous}. {detail}"),
                        None => format!("CAPABILITY_WARNING: {detail}"),
                    });
                }
                if json_flag {
                    let dispatch = dec.dispatch_overrides(host);
                    let mut fields = vec![
                        ("role".into(), JsonValue::String(dec.role)),
                        ("complexity".into(), JsonValue::String(dec.complexity)),
                        ("risk".into(), JsonValue::String(dec.risk)),
                        ("selected_tier".into(), JsonValue::String(dec.selected_tier)),
                        (
                            "requested_model".into(),
                            JsonValue::String(dec.requested_model),
                        ),
                        ("actual_model".into(), JsonValue::String(dec.actual_model)),
                        (
                            "requested_reasoning_effort".into(),
                            dec.requested_reasoning_effort
                                .map(JsonValue::String)
                                .unwrap_or(JsonValue::Null),
                        ),
                        (
                            "actual_reasoning_effort".into(),
                            JsonValue::String(dec.actual_reasoning_effort),
                        ),
                        ("dispatch_overrides".into(), dispatch),
                        (
                            "selection_reason".into(),
                            JsonValue::String(dec.selection_reason),
                        ),
                        (
                            "fallback_reason".into(),
                            dec.fallback_reason
                                .map(JsonValue::String)
                                .unwrap_or(JsonValue::Null),
                        ),
                        (
                            "escalation_count".into(),
                            JsonValue::num_u64(dec.escalation_count as u64),
                        ),
                        (
                            "capability_warning".into(),
                            dec.capability_warning
                                .map(JsonValue::String)
                                .unwrap_or(JsonValue::Null),
                        ),
                    ];
                    if !resolved.warnings.is_empty() {
                        fields.push((
                            "config_warnings".into(),
                            JsonValue::Array(
                                resolved
                                    .warnings
                                    .into_iter()
                                    .map(JsonValue::String)
                                    .collect(),
                            ),
                        ));
                    }
                    return Ok((JsonValue::Object(fields).to_json_pretty(), 0));
                }
                let mut lines = vec![
                    format!("role={}", dec.role),
                    format!("complexity={}", dec.complexity),
                    format!("risk={}", dec.risk),
                    format!("selected_tier={}", dec.selected_tier),
                    format!("requested_model={}", dec.requested_model),
                    format!("actual_model={}", dec.actual_model),
                    format!(
                        "requested_reasoning_effort={}",
                        dec.requested_reasoning_effort
                            .as_deref()
                            .unwrap_or("INHERITED")
                    ),
                    format!("actual_reasoning_effort={}", dec.actual_reasoning_effort),
                    format!("selection_reason={}", dec.selection_reason),
                    format!("escalation_count={}", dec.escalation_count),
                ];
                if let Some(fb) = dec.fallback_reason {
                    lines.push(format!("fallback_reason={fb}"));
                }
                if let Some(cw) = dec.capability_warning {
                    lines.push(format!("capability_warning={cw}"));
                }
                lines.extend(
                    resolved
                        .warnings
                        .into_iter()
                        .map(|w| format!("warning: {w}")),
                );
                return Ok((lines.join("\n"), 0));
            }

            let Some(k) = key.map(str::trim).filter(|s| !s.is_empty()) else {
                return Err(fail("CONFIG_FAIL: missing <key> (or --route <role>)", 1));
            };
            let Some(val) = get_effective_key_value(&resolved.config, k) else {
                return Err(fail(format!("CONFIG_FAIL: unknown config key '{k}'"), 1));
            };
            let canon_k = canonicalize_config_key(k).unwrap_or_else(|_| k.to_string());
            if canon_k == "review.bugbot" {
                if let Some(err) = resolved.key_validation_error("review.bugbot") {
                    return Err(fail(format!("CONFIG_INVALID: {err}"), 1));
                }
            }
            let src = resolved
                .sources
                .get(&canon_k)
                .copied()
                .unwrap_or(ConfigSource::Default);
            if json_flag {
                let obj = JsonValue::Object(vec![
                    ("key".into(), JsonValue::String(k.to_string())),
                    ("value".into(), toml_val_to_json(&val)),
                    ("source".into(), JsonValue::String(src.as_str().to_string())),
                ]);
                return Ok((obj.to_json_pretty(), 0));
            }
            if sources_flag {
                Ok((
                    format!("{}  # source={}", format_toml_value(&val), src.as_str()),
                    0,
                ))
            } else {
                Ok((format_toml_value(&val), 0))
            }
        }
        "set" => {
            let Some(k) = key.map(str::trim).filter(|s| !s.is_empty()) else {
                return Err(fail("CONFIG_FAIL: usage: b3 config set <key> <value>", 1));
            };
            let Some(raw_v) = value else {
                return Err(fail("CONFIG_FAIL: usage: b3 config set <key> <value>", 1));
            };
            let parsed_val = parse_cli_value_for_key(k, raw_v)
                .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
            let canon_k =
                canonicalize_config_key(k).map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
            let (table, field) = split_dot_key_for_toml(&canon_k)
                .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;

            let target_scope = scope.unwrap_or("personal");
            let target_path = match target_scope {
                "personal" => resolve_personal_config_path(user_home_ref)
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?,
                "project" => {
                    let root = repo_root.as_deref().ok_or_else(|| {
                        fail(
                            "CONFIG_FAIL: --scope project requires a repository root (--repo-root)",
                            1,
                        )
                    })?;
                    root.join(".b3").join("config.toml")
                }
                "policy" => {
                    return Err(fail(
                        "CONFIG_FORBIDDEN: governance policy (.b3/policy.toml) cannot be modified via b3 config set",
                        1,
                    ));
                }
                other => {
                    return Err(fail(
                        format!(
                            "CONFIG_FAIL: invalid --scope '{other}'; expected personal|project"
                        ),
                        1,
                    ));
                }
            };

            if path_has_reparse(&target_path) {
                return Err(fail(
                    format!(
                        "CONFIG_FAIL: refusing symlink/reparse config path at {}",
                        target_path.display()
                    ),
                    1,
                ));
            }
            if target_scope == "project" {
                check_project_config_not_git_tracked(&target_path, "project config")
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
            }
            // Lock both the mutation target and the other safe config layer
            // consulted by semantic validation. Acquiring in canonical order
            // prevents personal/project cross-validation from deadlocking or
            // accepting a combination that neither writer actually checked.
            let dependency = if target_scope == "personal" {
                repo_root
                    .as_deref()
                    .map(|root| root.join(".b3").join("config.toml"))
            } else {
                resolve_personal_config_path_with_fallback(user_home_ref, &mut Vec::new())
            };
            let _locks = if dry_run {
                Vec::new()
            } else {
                let mut targets = vec![target_path.as_path()];
                if let Some(p) = dependency.as_deref().filter(|p| {
                    !path_has_reparse(p) && !optional_config_has_regular_file_ancestor(p)
                }) {
                    targets.push(p);
                }
                acquire_config_mutation_locks(&targets)?
            };
            if path_has_reparse(&target_path) {
                return Err(fail(
                    format!(
                        "CONFIG_FAIL: refusing symlink/reparse config path at {}",
                        target_path.display()
                    ),
                    1,
                ));
            }
            if target_scope == "project" {
                check_project_config_not_git_tracked(&target_path, "project config")
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
            }
            let existing = if target_path.is_file() {
                read_file_bounded(&target_path, MAX_TOML_BYTES, "config file")
                    .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?
            } else if target_scope == "personal" {
                load_personal_config_template()
            } else {
                "# Project-local B3 preference overrides (Git-ignored)\n".to_string()
            };

            let updated = set_toml_key_preserving_comments(&existing, &table, &field, &parsed_val)
                .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;

            // Validate resulting config semantics (e.g. review.sizing threshold ordering) against
            // the effective merged layer stack before writing (R11).
            let check_doc =
                parse_toml_strict(&updated).map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
            let mut probe_warn = Vec::new();
            if target_scope == "personal" {
                let mut probe_cfg = B3Config::default();
                apply_doc(
                    &check_doc,
                    ConfigSource::Personal,
                    "personal",
                    &mut probe_cfg,
                    None,
                    &mut probe_warn,
                    None,
                );
                if probe_warn.is_empty() {
                    if let Some(ref root) = repo_root {
                        let proj_path = root.join(".b3").join("config.toml");
                        if let Some(Ok(proj_doc)) = read_toml_if_safe(&proj_path, "project config")
                        {
                            let mut base_cfg = resolve_personal_config(user_home_ref).config;
                            let base_sizing_v =
                                base_cfg.review.sizing.overlay_doc(&proj_doc).violations();
                            let new_sizing_v =
                                probe_cfg.review.sizing.overlay_doc(&proj_doc).violations();
                            for v in new_sizing_v {
                                if !base_sizing_v.contains(&v) {
                                    probe_warn.push(format!("review.sizing conflict: {v}"));
                                }
                            }
                            let mut base_warn = Vec::new();
                            apply_doc(
                                &proj_doc,
                                ConfigSource::Project,
                                "project",
                                &mut base_cfg,
                                None,
                                &mut base_warn,
                                None,
                            );
                            let mut merged_cfg = probe_cfg;
                            let mut merged_warn = Vec::new();
                            apply_doc(
                                &proj_doc,
                                ConfigSource::Project,
                                "project",
                                &mut merged_cfg,
                                None,
                                &mut merged_warn,
                                None,
                            );
                            for w in merged_warn {
                                if w.contains("review.sizing") && w.contains("reverting") {
                                    continue;
                                }
                                if !base_warn.contains(&w) {
                                    probe_warn.push(w);
                                }
                            }
                        }
                    }
                }
            } else {
                let mut probe_cfg = resolve_personal_config(user_home_ref).config;
                apply_doc(
                    &check_doc,
                    ConfigSource::Project,
                    "project",
                    &mut probe_cfg,
                    None,
                    &mut probe_warn,
                    None,
                );
            }
            if !probe_warn.is_empty() {
                return Err(fail(format!("CONFIG_FAIL: {}", probe_warn.join("; ")), 1));
            }

            if dry_run {
                return Ok((
                    format!(
                        "dry-run: set {canon_k} = {} in {}",
                        format_toml_value(&parsed_val),
                        target_path.display()
                    ),
                    0,
                ));
            }
            write_atomic_lf(&target_path, &updated)?;
            Ok((
                format!(
                    "updated {} ({} = {})",
                    target_path.display(),
                    canon_k,
                    format_toml_value(&parsed_val)
                ),
                0,
            ))
        }
        "validate" => {
            let mut errors = Vec::new();
            let mut checked = Vec::new();

            let personal_path = resolve_personal_config_path(user_home_ref)
                .map_err(|e| fail(format!("CONFIG_INVALID: {e}"), 1))?;
            let mut personal_cfg = B3Config::default();
            if let Some(res) = read_toml_if_safe(&personal_path, "personal config") {
                match res {
                    Ok(doc) => {
                        let mut w = Vec::new();
                        apply_doc(
                            &doc,
                            ConfigSource::Personal,
                            "personal",
                            &mut personal_cfg,
                            None,
                            &mut w,
                            None,
                        );
                        errors.extend(w);
                        checked.push(format!("personal:{}", personal_path.display()));
                    }
                    Err(e) => errors.push(e),
                }
            }

            if let Some(ref root) = repo_root {
                let proj_path = root.join(".b3").join("config.toml");
                if let Some(res) = read_toml_if_safe(&proj_path, "project config") {
                    match res {
                        Ok(doc) => {
                            let mut c = personal_cfg.clone();
                            let mut w = Vec::new();
                            apply_doc(
                                &doc,
                                ConfigSource::Project,
                                "project",
                                &mut c,
                                None,
                                &mut w,
                                None,
                            );
                            errors.extend(w);
                            checked.push(format!("project:{}", proj_path.display()));
                        }
                        Err(e) => errors.push(e),
                    }
                }
                let pol_toml = root.join(".b3").join("policy.toml");
                let has_toml = pol_toml.exists() || is_reparse_or_symlink(&pol_toml);
                if has_toml {
                    if path_has_reparse(&pol_toml) {
                        errors.push(format!("invalid policy path {}", pol_toml.display()));
                    } else {
                        match read_file_bounded(&pol_toml, MAX_TOML_BYTES, "policy.toml") {
                            Ok(raw) => {
                                match crate::guard::merge_policy::validate_policy_toml_text(&raw) {
                                    Ok(()) => {
                                        checked.push(format!("policy:{}", pol_toml.display()))
                                    }
                                    Err(e) => errors.push(format!("policy.toml: {e}")),
                                }
                            }
                            Err(e) => errors.push(e),
                        }
                    }
                }
            }

            if json_flag {
                let obj = JsonValue::Object(vec![
                    ("valid".into(), JsonValue::Bool(errors.is_empty())),
                    (
                        "checked".into(),
                        JsonValue::Array(checked.into_iter().map(JsonValue::String).collect()),
                    ),
                    (
                        "errors".into(),
                        JsonValue::Array(errors.iter().cloned().map(JsonValue::String).collect()),
                    ),
                ]);
                return Ok((obj.to_json_pretty(), if errors.is_empty() { 0 } else { 1 }));
            }
            if !errors.is_empty() {
                return Err(fail(format!("CONFIG_INVALID: {}", errors.join("; ")), 1));
            }
            if checked.is_empty() {
                Ok((
                    "CONFIG_VALID: using built-in defaults (no config files present)".to_string(),
                    0,
                ))
            } else {
                Ok((format!("CONFIG_VALID: {}", checked.join(", ")), 0))
            }
        }
        "init" => {
            let target_scope = scope.unwrap_or("personal");
            match target_scope {
                "personal" => {
                    let dest = resolve_personal_config_path(user_home_ref)
                        .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                    write_config_new_safe(
                        &dest,
                        load_personal_config_template,
                        force,
                        dry_run,
                        false,
                    )
                }
                "project" => {
                    let root = repo_root.as_deref().ok_or_else(|| {
                        fail(
                            "CONFIG_FAIL: --scope project requires a repository root (--repo-root)",
                            1,
                        )
                    })?;
                    let dest = root.join(".b3").join("config.toml");
                    check_project_config_not_git_tracked(&dest, "project config")
                        .map_err(|e| fail(format!("CONFIG_FAIL: {e}"), 1))?;
                    write_config_new_safe(
                        &dest,
                        || load_project_config_template(root),
                        force,
                        dry_run,
                        true,
                    )
                }
                other => Err(fail(
                    format!("CONFIG_FAIL: invalid --scope '{other}'; expected personal|project"),
                    1,
                )),
            }
        }
        other => Err(fail(
            format!("CONFIG_FAIL: unknown subcommand '{other}'"),
            1,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn v2910_f05_config_lock_leaf_transient_metadata_is_not_an_unsafe_ancestor() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("cfg-f05-leaf");
        let parent = tmp.join("config");
        fs::create_dir_all(&parent).unwrap();
        let lock = parent.join(CONFIG_WRITE_LOCK);
        fs::write(&lock, "fixture-owner\n").unwrap();

        // Model the observed Windows regular -> PermissionDenied ->
        // NotFound sequence without relying on scheduler timing. The
        // first exclusive create sees the held fixture marker; the second
        // attempt cannot inspect the deleting leaf; the third can create.
        let mut leaf_probes = 0;
        let mut ancestor_checks = 0;
        let acquired = ConfigMutationGuard::acquire_with_probes(
            lock.clone(),
            std::sync::Arc::new(CreatedConfigDirs::default()),
            |leaf| {
                assert_eq!(leaf, lock);
                leaf_probes += 1;
                match leaf_probes {
                    1 => fs::symlink_metadata(leaf),
                    2 => {
                        // The exclusive create must not have opened or
                        // changed another owner's marker.
                        assert_eq!(fs::read_to_string(leaf).unwrap(), "fixture-owner\n");
                        fs::remove_file(leaf).unwrap();
                        Err(ErrorKind::PermissionDenied.into())
                    }
                    3 => {
                        assert!(!leaf.exists(), "permission-denied step must not create");
                        fs::symlink_metadata(leaf)
                    }
                    _ => panic!("unexpected leaf probe"),
                }
            },
            |ancestor| {
                assert_eq!(
                    ancestor, parent,
                    "never reprobe the lock leaf as an ancestor"
                );
                ancestor_checks += 1;
                path_has_reparse(ancestor)
            },
        )
        .unwrap();
        assert_eq!(leaf_probes, 3);
        assert_eq!(ancestor_checks, 2);
        assert_eq!(fs::read_to_string(&lock).unwrap(), acquired.token);
        drop(acquired);
        assert!(!lock.exists());
    }

    #[test]
    fn v2910_f05_config_lock_still_rejects_nonregular_leaf_and_unsafe_ancestor() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("cfg-f05-negative");
        let parent = tmp.join("config");
        fs::create_dir_all(&parent).unwrap();
        let lock = parent.join(CONFIG_WRITE_LOCK);
        fs::create_dir(&lock).unwrap();
        let attempt = ConfigMutationGuard::acquire(
            lock.clone(),
            std::sync::Arc::new(CreatedConfigDirs::default()),
        );
        assert!(matches!(attempt, Err(ConfigLockAttemptError::Fatal(_))));
        assert!(lock.is_dir());
        fs::remove_dir(&lock).unwrap();

        // An absent leaf cannot make an unsafe ancestor safe. No marker
        // may be created when ancestor inspection fails closed.
        let attempt = ConfigMutationGuard::acquire_with_probes(
            lock.clone(),
            std::sync::Arc::new(CreatedConfigDirs::default()),
            |leaf| fs::symlink_metadata(leaf),
            |ancestor| {
                assert_eq!(ancestor, parent);
                true
            },
        );
        assert!(matches!(attempt, Err(ConfigLockAttemptError::Fatal(_))));
        assert!(!lock.exists());
    }

    #[test]
    fn v298_r02_prepared_waiter_rebuilds_after_directory_cleanup() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("cfg-r02");
        let target = tmp.join("z-existing/config.toml");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let dependency = tmp.join("a-missing/deep/.b3/config.toml");
        let owner = acquire_config_mutation_locks(&[&dependency]).unwrap();

        // Prepare while the creator holds its lock, then drop the creator
        // before the waiter attempts acquisition. This witnesses the exact
        // disappearance without any scheduling or timing dependency.
        let mut dirs = CreatedConfigDirs::default();
        let path = config_mutation_lock_path(&dependency, &mut dirs).unwrap();
        assert!(dirs.0.is_empty());
        drop(owner);
        assert!(!dependency.parent().unwrap().exists());
        let attempt = ConfigMutationGuard::acquire(path, std::sync::Arc::new(dirs));
        assert!(matches!(
            attempt,
            Err(ConfigLockAttemptError::DirectoryDisappeared(_))
        ));
        let locks = acquire_config_mutation_locks(&[&target, &dependency]).unwrap();
        assert_eq!(locks.len(), 2);
        assert!(dependency
            .parent()
            .unwrap()
            .join(CONFIG_WRITE_LOCK)
            .is_file());
        drop(locks);
        assert!(!tmp.join("a-missing").exists());
        assert!(target.parent().unwrap().is_dir());
        assert!(matches!(
            ConfigLockAttemptError::directory_io(
                std::io::Error::from(ErrorKind::PermissionDenied),
                fail("permission denied", 1),
            ),
            ConfigLockAttemptError::Fatal(_)
        ));
    }

    #[test]
    fn v298_r02_cleanup_never_deletes_unowned_waiter_directory() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("cfg-r02-owner");
        let dest = tmp.join("dependency/.b3/config.toml");
        let owner = acquire_config_mutation_locks(&[&dest]).unwrap();
        // Retain the creator's cleanup Arc to deterministically pause
        // between releasing its marker and attempting directory removal.
        let cleanup = owner[0]._created_dirs.clone();
        drop(owner);
        let waiter = acquire_config_mutation_locks(&[&dest]).unwrap();
        assert!(waiter[0]._created_dirs.0.is_empty());
        let lock = waiter[0].path.clone();
        let token = fs::read_to_string(&lock).unwrap();
        drop(cleanup);
        assert_eq!(fs::read_to_string(&lock).unwrap(), token);
        drop(waiter);
        assert!(!lock.exists());
        // The original creator could not remove a nonempty directory;
        // the waiter cannot safely claim ownership of an existing directory.
        // An empty directory may conservatively remain in this interleaving.
        assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 0);
    }
    #[test]
    fn v298_config_mutation_guard_owns_only_its_token_and_deduplicates_directory() {
        let root = std::env::temp_dir().join(format!(
            "b3-v298-config-lock-owner-{}",
            crate::fs::next_tmp_suffix()
        ));
        let nested = root.join(".b3");
        fs::create_dir_all(&root).unwrap();
        let first = nested.join("config.toml");
        let second = nested.join("other.toml");
        // Aliased directory paths and different destination filenames in one
        // directory must not cause self-deadlock or more than one lock.
        let alias = root.join(".").join(".b3").join("config.toml");
        let locks = acquire_config_mutation_locks(&[&first, &second, &alias]).unwrap();
        assert_eq!(locks.len(), 1);
        let lock = nested.join(CONFIG_WRITE_LOCK);
        let own = fs::read_to_string(&lock).unwrap();
        assert!(!own.is_empty());
        // Simulate an externally replaced marker in a disposable fixture.
        // The old guard must not delete another owner's token.
        fs::write(&lock, "another-owner\n").unwrap();
        drop(locks);
        assert_eq!(fs::read_to_string(&lock).unwrap(), "another-owner\n");
        fs::remove_file(&lock).unwrap();
        fs::remove_dir(&nested).unwrap();
        let locks = acquire_config_mutation_locks(&[&first]).unwrap();
        assert!(lock.exists());
        drop(locks);
        assert!(
            !nested.exists(),
            "empty directory created only for the lock must be removed"
        );
        // Cleanup is transaction-scoped, not per lock: a shared ancestor
        // must be removed only after its descendant lock has been dropped.
        let deep = nested.join("deep").join("config.toml");
        let locks = acquire_config_mutation_locks(&[&first, &deep]).unwrap();
        assert_eq!(locks.len(), 2);
        drop(locks);
        assert!(!nested.exists());

        // An invalid later target fails the whole acquisition and cleans
        // every directory created before the failure.
        let invalid = root.join(CONFIG_WRITE_LOCK);
        assert!(acquire_config_mutation_locks(&[&deep, &invalid]).is_err());
        assert!(!nested.exists());

        // A successful write (or foreign content) protects its containing
        // directory and ancestors from nonrecursive cleanup.
        let locks = acquire_config_mutation_locks(&[&deep]).unwrap();
        fs::write(&deep, "keep").unwrap();
        drop(locks);
        assert_eq!(fs::read_to_string(&deep).unwrap(), "keep");
        fs::remove_file(&deep).unwrap();
        fs::remove_dir(deep.parent().unwrap()).unwrap();
        fs::remove_dir(&nested).unwrap();
        fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn resolves_precedence_and_partial_fallback() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("cfg-unit");
        let home = tmp.join("home");
        let repo = tmp.join("repo");
        fs::create_dir_all(home.join(".b3")).unwrap();
        fs::create_dir_all(repo.join(".b3")).unwrap();

        fs::write(
            home.join(".b3/config.toml"),
            "[planning]\nunderstanding_threshold = 90\nclarification_gate = true\n[models.roles]\nplanning = [\"economy\", \"advanced\"]\n",
        )
        .unwrap();
        fs::write(
            repo.join(".b3/config.toml"),
            "[planning]\nunderstanding_threshold = \"bad\"\nclarification_gate = false\n[review.sizing]\nxs_max_loc = 500\nxs_max_files = 3\ns_max_loc = 200\n",
        )
        .unwrap();

        let res = resolve_config(
            Some(&repo),
            Some(&home),
            &[("review.max_iterations".to_string(), "8".to_string())],
        );
        assert!(!res.config.planning.clarification_gate);
        assert_eq!(
            res.sources.get("planning.clarification_gate"),
            Some(&ConfigSource::Project)
        );
        // Bad project threshold falls back cleanly to personal 90
        assert_eq!(res.config.planning.understanding_threshold, 90);
        assert_eq!(
            res.sources.get("planning.understanding_threshold"),
            Some(&ConfigSource::Personal)
        );
        // Invalid project review.sizing reverts cleanly without corrupting xs<s invariant
        assert_eq!(res.config.review.sizing, ReviewSizingConfig::default());
        assert_eq!(res.config.review.max_iterations, 8);
        assert_eq!(
            res.sources.get("review.max_iterations"),
            Some(&ConfigSource::Invocation)
        );
        assert!(res.files_read <= 2);
    }

    #[test]
    fn adaptive_routing_and_bounded_escalation() {
        let mut cfg = B3Config::default();
        cfg.models.tiers.economy = "model-l1".to_string();
        cfg.models.tiers.balanced = "model-l2".to_string();
        cfg.models.tiers.advanced = "model-l3".to_string();

        // Low complexity, low risk -> L1
        let d_low = route_model(
            &cfg,
            "implementation",
            ComplexityLevel::Low,
            RiskTier::Low,
            "codex",
            0,
            0,
            None,
            None,
        )
        .unwrap();
        assert_eq!(d_low.requested_model, "model-l1");
        assert_eq!(d_low.actual_model, "UNKNOWN");

        // Low complexity, HIGH risk -> L3 (never downgraded to economy!)
        let d_risk = route_model(
            &cfg,
            "implementation",
            ComplexityLevel::Low,
            RiskTier::High,
            "codex",
            0,
            0,
            None,
            Some("model-l3"),
        )
        .unwrap();
        assert_eq!(d_risk.requested_model, "model-l3");
        assert_eq!(d_risk.actual_model, "model-l3");

        // Escalation allowed for reasoning failure, denied for ordinary test failure
        assert!(
            evaluate_escalation(
                &cfg.models,
                "implementation",
                "codex",
                0,
                EscalationTrigger::RepeatedReasoningFailure
            )
            .0
        );
        assert!(
            !evaluate_escalation(
                &cfg.models,
                "implementation",
                "codex",
                0,
                EscalationTrigger::OrdinaryTestFailure
            )
            .0
        );
        // Single-entry role does not invent escalation targets
        assert!(
            !evaluate_escalation(
                &cfg.models,
                "security_reviewer",
                "codex",
                0,
                EscalationTrigger::DesignContradiction
            )
            .0
        );
    }

    #[test]
    fn resolves_context_config_bounds_and_precedence() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("ctx-unit");
        let home = tmp.join("home");
        let repo = tmp.join("repo");
        fs::create_dir_all(home.join(".b3")).unwrap();
        fs::create_dir_all(repo.join(".b3")).unwrap();

        fs::write(
            home.join(".b3/config.toml"),
            "[context]\nmode = \"native\"\npacket_max_bytes = 2048\n",
        )
        .unwrap();
        fs::write(
            repo.join(".b3/config.toml"),
            "[context]\nmode = \"bogus\"\npacket_max_bytes = 512\n",
        )
        .unwrap();

        let res = resolve_config(Some(&repo), Some(&home), &[]);
        assert_eq!(res.config.context.mode, ContextMode::Native);
        assert_eq!(res.config.context.packet_max_bytes, 2048);
        assert_eq!(
            res.sources.get("context.mode"),
            Some(&ConfigSource::Personal)
        );
        assert_eq!(
            res.sources.get("context.packet_max_bytes"),
            Some(&ConfigSource::Personal)
        );
        assert!(res
            .warnings
            .iter()
            .any(|w| w.contains("invalid context.mode")));
        assert!(res
            .warnings
            .iter()
            .any(|w| w.contains("invalid context.packet_max_bytes")));

        // Invocation override beats personal/project layers.
        let res_inv = resolve_config(
            Some(&repo),
            Some(&home),
            &[
                ("context.mode".to_string(), "adaptive".to_string()),
                ("context.packet_max_bytes".to_string(), "1024".to_string()),
            ],
        );
        assert_eq!(res_inv.config.context.mode, ContextMode::Adaptive);
        assert_eq!(res_inv.config.context.packet_max_bytes, 1024);
        assert_eq!(
            res_inv.sources.get("context.mode"),
            Some(&ConfigSource::Invocation)
        );
        assert_eq!(
            res_inv.sources.get("context.packet_max_bytes"),
            Some(&ConfigSource::Invocation)
        );
    }

    #[test]
    fn project_config_tracking_check_scopes_to_target_pathspec() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-cfg-track-scope-{}",
            crate::fs::next_tmp_suffix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let no_env: [(&str, &str); 0] = [];
        let run_g = |args: &[&str]| {
            let out = crate::git::run_git(&tmp, args, &no_env, None).unwrap();
            assert_eq!(
                out.exit_code,
                0,
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run_g(&["init"]);
        run_g(&["config", "user.name", "b3"]);
        run_g(&["config", "user.email", "b3@example.com"]);
        for idx in 0..20 {
            let p = tmp.join(format!("src/file_{idx}.rs"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "pub fn x() {}\n").unwrap();
        }
        run_g(&["add", "src"]);
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        let proj_cfg = tmp.join(".b3/config.toml");
        fs::write(&proj_cfg, "[models]\nrouting = \"fixed\"\n").unwrap();

        assert!(check_project_config_not_git_tracked(&proj_cfg, "project config").is_ok());
        run_g(&["add", "-f", ".b3/config.toml"]);
        let err = check_project_config_not_git_tracked(&proj_cfg, "project config")
            .expect_err("tracked .b3/config.toml must fail closed");
        assert!(err.contains("tracked in Git"), "{err}");

        // Index v4 prefix compression & linked worktree both enforce tracking check cleanly via git ls-files.
        run_g(&["commit", "-qm", "track v2"]);
        run_g(&["update-index", "--index-version", "4"]);
        let err_v4 = check_project_config_not_git_tracked(&proj_cfg, "project config")
            .expect_err("v4 tracked .b3/config.toml must fail closed");
        assert!(err_v4.contains("tracked in Git"), "{err_v4}");

        run_g(&["rm", "--cached", ".b3/config.toml"]);
        assert!(
            check_project_config_not_git_tracked(&proj_cfg, "project config").is_ok(),
            "v4 untracked .b3/config.toml must pass"
        );
        run_g(&["commit", "-qm", "untrack config"]);

        let wt = tmp.join("../b3-cfg-track-wt");
        let _ = fs::remove_dir_all(&wt);
        let wt_str = wt.to_string_lossy().into_owned();
        let out_wt = crate::git::run_git(
            &tmp,
            &["worktree", "add", "-q", "-b", "wt-cfg", &wt_str],
            &no_env,
            None,
        )
        .unwrap();
        assert_eq!(out_wt.exit_code, 0);
        fs::create_dir_all(wt.join(".b3")).unwrap();
        let wt_cfg = wt.join(".b3/config.toml");
        fs::write(&wt_cfg, "[models]\nrouting = \"fixed\"\n").unwrap();
        let wt_untracked = check_project_config_not_git_tracked(&wt_cfg, "project config");
        assert!(wt_untracked.is_ok(), "{wt_untracked:?}");
        let add_wt =
            crate::git::run_git(&wt, &["add", "-f", ".b3/config.toml"], &no_env, None).unwrap();
        assert_eq!(add_wt.exit_code, 0);
        assert!(check_project_config_not_git_tracked(&wt_cfg, "project config").is_err());
        let _ = fs::remove_dir_all(&wt);

        // Corrupt/unreadable .git/index fails closed via native git ls-files on cold path.
        fs::write(tmp.join(".git/index"), b"DIRC\x00\x00\x00\x02bad").unwrap();
        assert!(check_project_config_not_git_tracked(&proj_cfg, "project config").is_err());

        // Valid DIRC header containing an unknown mandatory `zzzz` extension fails closed via native git ls-files (F05).
        run_g(&["read-tree", "--empty"]);
        let idx_raw = fs::read(tmp.join(".git/index")).unwrap();
        let mut with_zzzz = idx_raw[..idx_raw.len() - 20].to_vec();
        with_zzzz.extend_from_slice(b"zzzz\x00\x00\x00\x00");
        with_zzzz.extend_from_slice(&[0u8; 20]);
        fs::write(tmp.join(".git/index"), &with_zzzz).unwrap();
        let err_zzzz = check_project_config_not_git_tracked(&proj_cfg, "project config")
            .expect_err("unknown mandatory zzzz index extension must fail closed via git ls-files");
        assert!(err_zzzz.contains("git ls-files failed"), "{err_zzzz}");
        let _ = fs::remove_dir_all(&tmp);
    }
}
