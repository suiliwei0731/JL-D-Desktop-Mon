use std::sync::{Arc, Mutex};

use livemon_protocol::InitialAdminAccount;

use crate::auth::AuthService;
use crate::cos::CosService;
use crate::error::{ManagerError, ManagerResult};
use crate::models::ManagerStatus;

pub struct AppState {
    pub auth: Arc<AuthService>,
    pub cos: Arc<CosService>,
    pub status: Arc<Mutex<ManagerStatus>>,
    initial_accounts: Mutex<Option<Vec<InitialAdminAccount>>>,
}

impl AppState {
    pub fn new(
        auth: Arc<AuthService>,
        cos: Arc<CosService>,
        initial_accounts: Vec<InitialAdminAccount>,
    ) -> Self {
        let status = ManagerStatus::starting(auth.server_id().to_owned());
        Self {
            auth,
            cos,
            status: Arc::new(Mutex::new(status)),
            initial_accounts: Mutex::new(Some(initial_accounts)),
        }
    }

    pub fn status(&self) -> ManagerResult<ManagerStatus> {
        self.status
            .lock()
            .map(|status| status.clone())
            .map_err(|_| ManagerError::State)
    }

    pub fn take_initial_accounts(&self) -> ManagerResult<Vec<InitialAdminAccount>> {
        self.initial_accounts
            .lock()
            .map(|mut accounts| accounts.take().unwrap_or_default())
            .map_err(|_| ManagerError::State)
    }
}
