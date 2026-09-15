//! Social Account Agent — normalized event/draft DTOs, policy, and connector models.
//!
//! These types are platform-agnostic. Each platform connector (QQ, etc.) translates
//! its native payloads into these normalized shapes before they enter Elaina.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── Schema version ──────────────────────────────────────────────────────

pub const SOCIAL_EVENT_SCHEMA_VERSION: u32 = 1;

// ── Inbound: normalized social event ────────────────────────────────────

/// A platform-agnostic inbound social event. Every connector translates its
/// native webhook/poll payload into this shape before it touches Elaina.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialInboundEvent {
    pub schema_version: u32,

    /// Globally unique event id, e.g. "social_evt_<timestamp>_<seq>"
    pub event_id: String,

    /// Platform key: "qq", "discord", "telegram", etc.
    pub platform: String,

    /// Which connector instance produced this event, e.g. "qq_bot_elaina_lab"
    pub connector_id: String,

    /// Platform account id the event arrived at (bot/public account id)
    pub account_id: String,

    /// Conversation scope id (group id, channel id, or DM thread id)
    pub conversation_id: String,

    /// DM / group / channel / thread
    pub conversation_type: ConversationType,

    /// Platform user id of the sender (from the official API, never user-supplied)
    pub sender_id: String,

    /// Display name if the platform provides one
    #[serde(default)]
    pub sender_display: String,

    /// The message text content
    #[serde(default)]
    pub text: String,

    /// Attachments (file URLs, image refs, etc.) — platform-specific shape
    #[serde(default)]
    pub attachments: Vec<Value>,

    /// When the platform says the message was received
    pub received_at: DateTime<Utc>,

    /// Opaque reference to the raw platform payload for audit/debug
    #[serde(default)]
    pub raw_ref: Option<String>,

    /// Risk classification computed by the connector
    #[serde(default)]
    pub risk: SocialEventRisk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialEventRisk {
    /// Who can see this conversation
    #[serde(default)]
    pub external_visibility: ExternalVisibility,

    /// Whether this sender is in the connector's trusted-sender list
    #[serde(default)]
    pub trusted_sender: bool,

    /// Whether Elaina was explicitly @mentioned or replied-to
    #[serde(default)]
    pub mentions_elaina: bool,
}

impl Default for SocialEventRisk {
    fn default() -> Self {
        Self {
            external_visibility: ExternalVisibility::Private,
            trusted_sender: false,
            mentions_elaina: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalVisibility {
    Private,
    Group,
    Public,
}

impl Default for ExternalVisibility {
    fn default() -> Self {
        Self::Private
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationType {
    #[serde(rename = "dm")]
    Dm,
    #[serde(rename = "group")]
    Group,
    #[serde(rename = "channel")]
    Channel,
    #[serde(rename = "thread")]
    Thread,
}

// ── Outbound: draft before send ─────────────────────────────────────────

/// An outbound message that requires approval before actually sending.
/// All external replies start as drafts unless policy explicitly allows
/// auto-reply for a narrow, low-risk category.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialOutboundDraft {
    /// Globally unique draft id, e.g. "social_draft_<timestamp>_<seq>"
    pub draft_id: String,

    pub platform: String,

    pub connector_id: String,

    /// Which conversation this reply targets
    pub conversation_id: String,

    /// The inbound event this draft answers (None for scheduled/proactive posts)
    #[serde(default)]
    pub reply_to_event_id: Option<String>,

    /// The message text to send
    pub text: String,

    /// Where this message will appear
    pub visibility: ExternalVisibility,

    /// Whether this draft requires explicit user approval before sending
    pub requires_approval: bool,

    /// What kind of approval is needed
    #[serde(default)]
    pub approval_kind: Option<SocialApprovalKind>,

    /// When this draft expires (platform may have send-window constraints)
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,

    /// Audit metadata
    pub audit: SocialDraftAudit,

    /// Current lifecycle status
    #[serde(default)]
    pub status: DraftStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialApprovalKind {
    #[serde(rename = "social_send_message")]
    SocialSendMessage,
    #[serde(rename = "social_send_coding_reply")]
    SocialSendCodingReply,
    #[serde(rename = "social_send_broadcast")]
    SocialSendBroadcast,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialDraftAudit {
    pub reason: String,

    /// Which policy rule produced this draft requirement
    #[serde(default)]
    pub policy: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStatus {
    Pending,
    Approved,
    Rejected,
    Sent,
    Expired,
    Cancelled,
}

impl Default for DraftStatus {
    fn default() -> Self {
        Self::Pending
    }
}

// ── Connector policy ────────────────────────────────────────────────────

/// Per-connector policy configuration. Controls which senders, conversations,
/// and commands are allowed, as well as outbound and memory behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorPolicy {
    pub connector_id: String,

    pub platform: String,

    /// Whether this connector is currently accepting events
    #[serde(default)]
    pub enabled: bool,

    /// Whether authorized inbound events are only observed or may also be
    /// interpreted as commands. Observation is the safe default.
    #[serde(default)]
    pub access_mode: SocialAccessMode,

    /// Platform user ids allowed to send commands
    #[serde(default)]
    pub allowed_senders: Vec<String>,

    /// Conversation ids allowed to receive commands from
    #[serde(default)]
    pub allowed_conversations: Vec<String>,

    /// Which command categories are enabled for this connector
    #[serde(default)]
    pub allowed_commands: Vec<SocialCommandCategory>,

    /// How outbound messages are handled
    #[serde(default)]
    pub outbound_policy: OutboundPolicy,

    /// Whether social messages can be written to long-term memory
    #[serde(default)]
    pub memory_policy: SocialMemoryPolicy,

    /// Per-connector rate limits
    #[serde(default)]
    pub rate_limits: ConnectorRateLimits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialAccessMode {
    /// Persist fresh, allowlisted events to the bounded social inbox only.
    ObserveOnly,
    /// Allow the explicit slash-command bridge after event ingestion.
    CommandBridge,
}

impl Default for SocialAccessMode {
    fn default() -> Self {
        Self::ObserveOnly
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialCommandCategory {
    /// Natural language dialogue (no coding side effects)
    Dialogue,
    /// Start a new coding-agent session
    CodingStart,
    /// Query coding-agent session status
    CodingStatus,
    /// Approve a pending coding action
    CodingApprove,
    /// Cancel a coding session
    CodingCancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboundPolicy {
    /// All external messages are drafts and need approval
    #[serde(rename = "draft_external_messages")]
    DraftExternalMessages,
    /// Private DMs auto-send, group/public drafts
    #[serde(rename = "draft_public_only")]
    DraftPublicOnly,
    /// Low-risk status replies auto-send, everything else drafts
    #[serde(rename = "auto_reply_status_only")]
    AutoReplyStatusOnly,
}

impl Default for OutboundPolicy {
    fn default() -> Self {
        Self::DraftExternalMessages
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialMemoryPolicy {
    /// No social messages enter long-term memory
    #[serde(rename = "no_long_term_memory_without_opt_in")]
    NoLongTermMemoryWithoutOptIn,
    /// Trusted-sender private messages may be summarized into memory
    #[serde(rename = "trusted_private_summary")]
    TrustedPrivateSummary,
    /// Explicit opt-in per-conversation
    #[serde(rename = "per_conversation_opt_in")]
    PerConversationOptIn,
}

impl Default for SocialMemoryPolicy {
    fn default() -> Self {
        Self::NoLongTermMemoryWithoutOptIn
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorRateLimits {
    /// Max messages per minute (all senders combined)
    #[serde(default = "default_messages_per_minute")]
    pub messages_per_minute: u32,

    /// Max coding commands per hour per sender
    #[serde(default = "default_coding_commands_per_hour")]
    pub coding_commands_per_hour: u32,
}

impl Default for ConnectorRateLimits {
    fn default() -> Self {
        Self {
            messages_per_minute: default_messages_per_minute(),
            coding_commands_per_hour: default_coding_commands_per_hour(),
        }
    }
}

fn default_messages_per_minute() -> u32 {
    12
}
fn default_coding_commands_per_hour() -> u32 {
    6
}

// ── Connector status ────────────────────────────────────────────────────

/// Reported by the connector sidecar to indicate health and operational state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorStatus {
    pub connector_id: String,

    pub platform: String,

    /// Whether the connector is running and accepting events
    #[serde(default)]
    pub running: bool,

    /// Whether the connector is enabled in policy
    #[serde(default)]
    pub enabled: bool,

    /// Current inbound behavior reported by the connector process.
    #[serde(default)]
    pub access_mode: SocialAccessMode,

    /// ISO8601 timestamp of last successful platform connection
    #[serde(default)]
    pub last_connected_at: Option<String>,

    /// ISO8601 timestamp of last received inbound event
    #[serde(default)]
    pub last_event_at: Option<String>,

    /// Number of events received since connector start
    #[serde(default)]
    pub events_received: u64,

    /// Number of commands dispatched to Elaina runtime
    #[serde(default)]
    pub commands_dispatched: u64,

    /// Number of outbound messages sent
    #[serde(default)]
    pub outbound_sent: u64,

    /// Current error message if connector is in a failed state
    #[serde(default)]
    pub error: Option<String>,
}

// ── Domestic platform capability catalog ──────────────────────────────

/// Honest availability states for domestic social surfaces. A catalog entry
/// never implies that account credentials or user authorization already exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialPlatformAvailability {
    ImplementedCredentialsRequired,
    OfficialAdapterRequired,
    ManualAssistOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialPlatformCapability {
    ObserveAuthorizedMessages,
    ReadPublicContent,
    SearchPublicContent,
    ReadTrends,
    ReceiveWebhooks,
    LiveEvents,
    DraftOutbound,
    ApprovedOutbound,
    CommandBridge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialPlatformCatalogEntry {
    pub platform: String,
    pub display_name: String,
    pub availability: SocialPlatformAvailability,
    pub official_route: String,
    pub capabilities: Vec<SocialPlatformCapability>,
    pub requires_user_authorization: bool,
    pub unattended_personal_account_access: bool,
    pub note: String,
}

/// Platform catalog shown by the social-account control surface. Only QQ has
/// an implemented local adapter today; the other entries document official,
/// scoped routes that must be implemented and authorized before use.
pub fn domestic_social_platform_catalog() -> Vec<SocialPlatformCatalogEntry> {
    use SocialPlatformAvailability::{
        ImplementedCredentialsRequired, ManualAssistOnly, OfficialAdapterRequired,
    };
    use SocialPlatformCapability::{
        ApprovedOutbound, CommandBridge, DraftOutbound, LiveEvents, ObserveAuthorizedMessages,
        ReadPublicContent, ReadTrends, ReceiveWebhooks, SearchPublicContent,
    };

    vec![
        SocialPlatformCatalogEntry {
            platform: "qq_bot".into(),
            display_name: "QQ 官方机器人".into(),
            availability: ImplementedCredentialsRequired,
            official_route: "QQ Bot Gateway/API".into(),
            capabilities: vec![
                ObserveAuthorizedMessages,
                LiveEvents,
                DraftOutbound,
                ApprovedOutbound,
                CommandBridge,
            ],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "本地连接器已实现；需要有效 AppID/AppSecret 和发送者、会话允许列表。".into(),
        },
        SocialPlatformCatalogEntry {
            platform: "weibo".into(),
            display_name: "微博开放平台".into(),
            availability: OfficialAdapterRequired,
            official_route: "Weibo Open API/CLI".into(),
            capabilities: vec![
                ReadPublicContent,
                SearchPublicContent,
                ReadTrends,
                DraftOutbound,
                ApprovedOutbound,
            ],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "官方读取、检索与趋势能力可接入；仍需安装适配器并完成账号授权。".into(),
        },
        SocialPlatformCatalogEntry {
            platform: "wechat_official".into(),
            display_name: "微信公众号".into(),
            availability: OfficialAdapterRequired,
            official_route: "WeChat Official Account callbacks/API".into(),
            capabilities: vec![
                ObserveAuthorizedMessages,
                ReceiveWebhooks,
                DraftOutbound,
                ApprovedOutbound,
            ],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "仅限已授权公众号的消息与接口范围，不等于读取个人微信、朋友圈或任意文章。".into(),
        },
        SocialPlatformCatalogEntry {
            platform: "wecom".into(),
            display_name: "企业微信".into(),
            availability: OfficialAdapterRequired,
            official_route: "WeCom application callbacks/API".into(),
            capabilities: vec![
                ObserveAuthorizedMessages,
                ReceiveWebhooks,
                DraftOutbound,
                ApprovedOutbound,
                CommandBridge,
            ],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "需要企业自建应用和管理员授权，能力受应用可见范围约束。".into(),
        },
        SocialPlatformCatalogEntry {
            platform: "bilibili".into(),
            display_name: "哔哩哔哩开放平台".into(),
            availability: OfficialAdapterRequired,
            official_route: "Bilibili Open Platform API/Webhooks".into(),
            capabilities: vec![
                ReadPublicContent,
                ObserveAuthorizedMessages,
                ReceiveWebhooks,
                LiveEvents,
                DraftOutbound,
                ApprovedOutbound,
            ],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "需要开发者资质、应用审核及关联账号授权；不使用未公开网页接口。".into(),
        },
        SocialPlatformCatalogEntry {
            platform: "consumer_clients".into(),
            display_name: "个人微信/QQ及其他消费端".into(),
            availability: ManualAssistOnly,
            official_route: "Visible manual assist".into(),
            capabilities: vec![],
            requires_user_authorization: true,
            unattended_personal_account_access: false,
            note: "小红书、抖音、知乎等没有合适官方授权接口时，仅允许可见的人工辅助。".into(),
        },
    ]
}

// ── Audit record ─────────────────────────────────────────────────────────

/// A single entry in the social-account audit trail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialAuditEntry {
    /// Globally unique audit entry id
    pub audit_id: String,

    pub connector_id: String,

    pub platform: String,

    /// What happened
    pub action: SocialAuditAction,

    /// Which conversation / sender was involved
    #[serde(default)]
    pub conversation_id: Option<String>,

    #[serde(default)]
    pub sender_id: Option<String>,

    /// Reference to related event, draft, or command
    #[serde(default)]
    pub reference_id: Option<String>,

    /// ISO8601 when this entry was created
    pub created_at: String,

    /// Human-readable reason
    pub reason: String,

    /// Additional structured data
    #[serde(default)]
    pub extra: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialAuditAction {
    EventReceived,
    EventRejected,
    CommandDispatched,
    DraftCreated,
    DraftApproved,
    DraftRejected,
    OutboundSent,
    OutboundFailed,
    ConnectorStarted,
    ConnectorStopped,
    ConnectorFailed,
    RateLimited,
    SenderBlocked,
}

// ── Social-originated command ────────────────────────────────────────────

/// The parsed result of a social command message (e.g. "/coding fix tests").
/// This is the bridge between social message text and Elaina command dispatch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedSocialCommand {
    /// Original inbound event id
    pub event_id: String,

    pub platform: String,

    pub connector_id: String,

    pub conversation_id: String,

    pub conversation_type: ConversationType,

    pub sender_id: String,

    pub sender_display: String,

    /// Which slash command was recognized
    pub command: SocialSlashCommand,

    /// The text after the slash command
    #[serde(default)]
    pub argument: String,

    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialSlashCommand {
    /// /elaina — natural language dialogue
    Elaina,
    /// /coding — coding agent request
    Coding,
    /// /status — query status
    Status,
    /// /approve — approve a pending action
    Approve,
    /// /reject — reject a pending action
    Reject,
    /// /cancel — cancel a session
    Cancel,
    /// /diff — request diff summary
    Diff,
    /// /help — request help text
    Help,
}

impl SocialSlashCommand {
    /// Parse from the command text after the leading "/".
    pub fn parse(command_text: &str) -> Option<Self> {
        let cmd = command_text.trim().to_lowercase();
        let (cmd_name, _) = cmd.split_once(' ').unwrap_or((&cmd, ""));
        match cmd_name {
            "elaina" => Some(Self::Elaina),
            "coding" => Some(Self::Coding),
            "status" => Some(Self::Status),
            "approve" => Some(Self::Approve),
            "reject" => Some(Self::Reject),
            "cancel" => Some(Self::Cancel),
            "diff" => Some(Self::Diff),
            "help" => Some(Self::Help),
            _ => None,
        }
    }

    pub fn to_command_category(&self) -> Option<SocialCommandCategory> {
        match self {
            Self::Elaina => Some(SocialCommandCategory::Dialogue),
            Self::Coding => Some(SocialCommandCategory::CodingStart),
            Self::Status => Some(SocialCommandCategory::CodingStatus),
            Self::Approve => Some(SocialCommandCategory::CodingApprove),
            Self::Cancel => Some(SocialCommandCategory::CodingCancel),
            // Reject, Diff, Help are informational and don't need a command category
            Self::Reject | Self::Diff | Self::Help => None,
        }
    }
}

// ── Capacity / bounded storage models ───────────────────────────────────

pub const DEFAULT_INBOX_MAX_EVENTS: usize = 1000;
pub const DEFAULT_DRAFTS_MAX: usize = 500;
pub const DEFAULT_AUDIT_MAX_ENTRIES: usize = 5000;

// ── Inline tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_social_slash_commands() {
        assert_eq!(
            SocialSlashCommand::parse("elaina こんにちは"),
            Some(SocialSlashCommand::Elaina)
        );
        assert_eq!(
            SocialSlashCommand::parse("coding fix the failing tests"),
            Some(SocialSlashCommand::Coding)
        );
        assert_eq!(
            SocialSlashCommand::parse("status"),
            Some(SocialSlashCommand::Status)
        );
        assert_eq!(
            SocialSlashCommand::parse("approve approval_123"),
            Some(SocialSlashCommand::Approve)
        );
        assert_eq!(SocialSlashCommand::parse("unknown_cmd"), None);
        assert_eq!(SocialSlashCommand::parse(""), None);
    }

    #[test]
    fn slash_command_to_category() {
        assert_eq!(
            SocialSlashCommand::Elaina.to_command_category(),
            Some(SocialCommandCategory::Dialogue)
        );
        assert_eq!(
            SocialSlashCommand::Coding.to_command_category(),
            Some(SocialCommandCategory::CodingStart)
        );
        assert_eq!(SocialSlashCommand::Help.to_command_category(), None);
    }

    #[test]
    fn outbound_draft_defaults_to_pending() {
        let draft = SocialOutboundDraft {
            draft_id: "social_draft_1".into(),
            platform: "qq".into(),
            connector_id: "qq_bot_elaina_lab".into(),
            conversation_id: "group_1".into(),
            reply_to_event_id: None,
            text: "测试回复".into(),
            visibility: ExternalVisibility::Group,
            requires_approval: true,
            approval_kind: Some(SocialApprovalKind::SocialSendMessage),
            expires_at: None,
            audit: SocialDraftAudit {
                reason: "External group message".into(),
                policy: "ask_before_external_send".into(),
            },
            status: DraftStatus::default(),
        };
        assert_eq!(draft.status, DraftStatus::Pending);
    }

    #[test]
    fn connector_rate_limits_have_sensible_defaults() {
        let limits = ConnectorRateLimits::default();
        assert_eq!(limits.messages_per_minute, 12);
        assert_eq!(limits.coding_commands_per_hour, 6);
    }

    #[test]
    fn outbound_policy_defaults_to_draft_all() {
        assert_eq!(
            OutboundPolicy::default(),
            OutboundPolicy::DraftExternalMessages
        );
    }

    #[test]
    fn memory_policy_defaults_to_no_memory() {
        assert_eq!(
            SocialMemoryPolicy::default(),
            SocialMemoryPolicy::NoLongTermMemoryWithoutOptIn
        );
    }

    #[test]
    fn social_access_defaults_to_observe_only() {
        assert_eq!(SocialAccessMode::default(), SocialAccessMode::ObserveOnly);
    }

    #[test]
    fn domestic_catalog_distinguishes_real_and_manual_routes() {
        let catalog = domestic_social_platform_catalog();
        let qq = catalog
            .iter()
            .find(|entry| entry.platform == "qq_bot")
            .expect("QQ official bot route must remain visible");
        assert_eq!(
            qq.availability,
            SocialPlatformAvailability::ImplementedCredentialsRequired
        );
        assert!(qq
            .capabilities
            .contains(&SocialPlatformCapability::ObserveAuthorizedMessages));
        assert!(!qq.unattended_personal_account_access);

        let consumer_clients = catalog
            .iter()
            .find(|entry| entry.platform == "consumer_clients")
            .expect("manual-only consumer route must be explicit");
        assert_eq!(
            consumer_clients.availability,
            SocialPlatformAvailability::ManualAssistOnly
        );
        assert!(consumer_clients.capabilities.is_empty());
    }
}
