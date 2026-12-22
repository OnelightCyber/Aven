#![forbid(unsafe_code)]

pub mod accelerator;
/// Whether a tab is making sound, and whether the person muted it.
pub mod audio;
pub mod blocker;
pub mod bookmarks;
pub mod browsing_data;
pub mod certificates;
/// Tracking parameters taken out of addresses before they open or are copied.
pub mod clean_links;
pub mod commands;
pub mod downloads;
pub mod export;
pub mod extension_data;
pub mod extensions;
/// What game mode does, game by game.
pub mod game_profiles;
pub mod geometry;
pub mod http_auth;
pub mod icon;
pub mod ids;
pub mod injection;
pub mod item;
pub mod items;
pub mod layout;
pub mod login_fill;
pub mod macos;
/// What a tab's media is doing, and which tab the sidebar's player follows.
pub mod media;
pub mod navigation;
/// Markdown notes the person owns, described by an index built from the files.
pub mod notes;
pub mod permissions;
pub mod ports;
pub mod profiles;
pub mod proxy;
/// The page in front read aloud by a voice installed on the PC.
pub mod read_aloud;
/// The article of the page in front, shown alone over the page.
pub mod reader_mode;
pub mod runtime_security;
pub mod scam_guard;
/// Pictures of the page in front: their bounds, parts and names.
pub mod screenshot;
pub mod search;
pub mod session;
pub mod site_list;
pub mod spaces;
pub mod split;
/// Time on the web and focus sessions.
pub mod time;
pub mod userscripts;
pub mod webkitgtk;
pub mod webview2;
pub mod windows;
pub mod work;
/// Page zoom levels and their bounds.
pub mod zoom;

/// Allowlisted application appearance preferences.
pub mod preferences;
/// The list of setups the community shares, read as untrusted text.
pub mod setup_gallery;
/// Named sets of appearance choices, saved and carried as files.
pub mod setups;
/// What devices sync, the code that pairs them, and how changes are merged.
pub mod sync;
/// Colour themes and the window ground native derives from them.
pub mod theme;

/// Durable user-authored resources shared by Browse and Work.
pub mod resources;
