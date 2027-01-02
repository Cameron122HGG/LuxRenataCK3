//! Core of the Lux Renata toolkit. Reads a CK3 mod; never writes into it. Everything it makes goes to the toolkit's drafts.
pub mod audit;
pub mod calendar;
pub mod cards;
pub mod checks;
pub mod drafts;
pub mod errors;
pub mod faces;
pub mod history;
pub mod land;
pub mod lore;
pub mod loreedit;
pub mod loretext;
pub mod map;
pub mod notes;
pub mod paint;
pub mod parse;
pub mod port;
pub mod project;
pub mod setbuild;
pub mod setdraft;
pub mod sets;
pub mod suggest;
pub mod tabs;
pub mod tools;
pub mod vanilla;
pub mod world;
pub mod write;

pub use calendar::{Calendar, Date};
pub use checks::Issue;
pub use project::Project;
pub use world::World;

pub type Map<K, V> = rustc_hash::FxHashMap<K, V>;
pub type Set<K> = rustc_hash::FxHashSet<K>;
