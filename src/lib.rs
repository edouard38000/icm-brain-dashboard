//! The scanner behind the dashboard. The pages that draw it are in `web/`.

mod care;
mod demo;
mod refs;
mod scan;
mod shell;
mod usage;
mod words;

pub use care::{Care, Fix, SPANS, Used, Visit};
pub use demo::set_up as set_up_demo;
pub use refs::{Ref, extract, hide_secrets, render};
pub use scan::{Graph, Note, Roots, Scanner};
pub use shell::files_of;
pub use usage::{BULK, Kind, Moment, Pass, Reader, Target, Use, day, moment};
