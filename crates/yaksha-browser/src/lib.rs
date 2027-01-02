//! What the app, the bridge and the browser extension agree on.
//!
//! Everything that arrives here may come from a hostile page or a broken extension, so each part
//! refuses what it does not know. This crate is unaudited: use test data only.
#![forbid(unsafe_code)]

mod channel;
mod frame;
mod hosts;
mod message;
mod near;
mod site;

pub use channel::{Listener, Stream, Whereabouts, connect, listen};
pub use frame::{LIMIT, PICTURE_LIMIT, read_frame, read_question, write_frame};
pub use hosts::{Browser, Found, Hosts, Roots};
pub use message::{
    Answer, Ask, Event, Kinship, Login, Look, Near, Places, Problem, Refusal, Reply, Request,
    State, parse_request,
};
pub use near::{lookalike, related};
pub use site::Site;

/// The name under which browsers know the bridge.
pub const HOST: &str = "io.github.0xviki.yaksha";

/// The public key in the extension's manifest. Chromium makes the extension's ID from it, so the
/// ID is the same on every computer, also before there is a store version. Nobody has the private
/// key: it was thrown away, because only packages outside a store need it.
pub const EXTENSION_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAzjk1rRyH6fMZEr9U11tisP33FCIbftfFLc+YVJ/QLZc0vTVrCaPbXYSEoDUFbykafaZ1J0nRslxqi5U9ao2ycpruhcoQXrEMnF2aXCP0+FouvJUWghWcDc9z66CosNnJ/liM3DWbmH6lc6ejTDeh8uVC2bSobcxNx2Lr+P0VcGlJsyvXcpsRLVAjoQvVH4IaRTxdCm0qPDyz4TbdzyTGxKGAiHHOvk3SUdKCR3E0VBOL8vTL+JLv30B2H1cfOU6ijzBBX+aU4gq5tbB8OcralyC2DWt46ttXhvt75G4ygIrU2Pw7Oi7v7InNR3nKqFUo+8qZGyidCqxIj2AH4jurVQIDAQAB";
pub const CHROMIUM_EXTENSION: &str = "cgjiogipppbonampglbpaamgpllipfgd";
pub const FIREFOX_EXTENSION: &str = "yaksha@0xviki.github.io";
