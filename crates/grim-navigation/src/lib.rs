//! Game-agnostic room terrain, weighted routes, destination search, and auto-walk.

mod autowalk;
mod hooks;
mod pace;
mod routing;
mod search;
mod terrain;

pub use autowalk::{
    cancel, dir_list, guard_revoked_move, short_dir, start_walk, walk_progress, AutoWalks,
    STEP_INTERVAL_SECS,
};
pub use hooks::{NavigationHooks, NavigationPlugin, NavigationSystems};
pub use pace::{revoke_cancel_input, tick};
pub use routing::{concealed_rooms, route_map, RouteMap};
pub use search::{
    any_match, damerau, normalize, query_over_limit, search, SearchOutcome, QUERY_TOO_LONG,
};
pub use terrain::{classify_room, room_terrain, RoomTerrain};
