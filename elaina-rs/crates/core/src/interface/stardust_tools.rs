//! The built-in Stardust tools' identities, shared by chat settings and the
//! runtime tool host.

/// The built-in tool that needs an explicit search route.
pub const WEB_SEARCH_TOOL: &str = "capability.stardust_web_search";
pub const BUILT_IN_TOOL_IDS: [&str; 6] = [
    "capability.stardust_time",
    "capability.stardust_list_sources",
    "capability.stardust_read_source",
    "capability.stardust_search_knowledge",
    "capability.stardust_read_webpage",
    WEB_SEARCH_TOOL,
];
/// Bytes one built-in tool's receipt may take.
pub const MAX_TOOL_RESULT: usize = 64 * 1024;
