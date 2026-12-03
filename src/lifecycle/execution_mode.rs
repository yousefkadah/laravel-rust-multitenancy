use crate::support::string_enum;

string_enum! {
    /// Where the create pipeline runs (`TENANCY_QUEUE_LIFECYCLE`).
    #[derive(Default)]
    pub enum ExecutionMode("execution mode") {
        /// Inline, before [`Tenancy::create`](crate::Tenancy::create) returns. The default.
        #[default]
        Sync = "sync",
        /// In a queued job, so sign-ups return at once.
        Queued = "queued" | "queue",
    }
}

impl From<bool> for ExecutionMode {
    /// `true` (as in `TENANCY_QUEUE_LIFECYCLE=true`) means queued.
    fn from(queued: bool) -> Self {
        if queued { Self::Queued } else { Self::Sync }
    }
}
