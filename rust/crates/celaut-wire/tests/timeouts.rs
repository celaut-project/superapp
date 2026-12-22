//! The time limit of each call that sends or receives a bibliography: the default of a connection is too short for
//! a message of many megabytes, and the node charges some of these calls before it answers.
use std::sync::Mutex;
use std::time::Duration;

use bee_rpc::frame::Part;
use celaut_proto::celaut::Configuration;
use celaut_wire::gateway::{
    self, ResourceChange, ServiceRequest, RESOURCES_TIMEOUT, SETTINGS_TIMEOUT, START_TIMEOUT,
};
use celaut_wire::statement::{Rates, StatementRequest};
use celaut_wire::{Transport, WireError};

/// Keeps the method and the time limit of each call, and gives no answer. `None` is the default limit.
#[derive(Default)]
struct Limits(Mutex<Vec<(String, Option<Duration>)>>);

impl Transport for Limits {
    async fn call(&self, method: &str, _: Vec<Part>, _: &[i32]) -> Result<Vec<Part>, WireError> {
        self.0.lock().unwrap().push((method.into(), None));
        Err(WireError::Timeout)
    }

    async fn call_with_timeout(
        &self,
        method: &str,
        _: Vec<Part>,
        _: &[i32],
        timeout: Duration,
    ) -> Result<Vec<Part>, WireError> {
        self.0.lock().unwrap().push((method.into(), Some(timeout)));
        Err(WireError::Timeout)
    }
}

#[tokio::test]
async fn each_call_with_a_bibliography_has_its_own_time_limit() {
    let limits = Limits::default();
    let request = ServiceRequest {
        client_id: "client".into(),
        service_id: [0; 32],
        configuration: Configuration::default(),
    };
    let statement = StatementRequest {
        token: "token".into(),
        from_seq: 0,
        to_seq: 0,
        instance_ref: String::new(),
        remaining_hops: 1,
    };
    let _ = gateway::get_service_estimated_cost(&limits, "peer", &request).await;
    let _ = gateway::start_service(&limits, &request).await;
    let _ = gateway::get_metrics(&limits, "token").await;
    let _ = gateway::modify_system_resources(&limits, "token", "client", ResourceChange::default()).await;
    let _ = gateway::get_balance_statement(
        &limits, "peer", "client", &statement, &Rates { query_mu: 1, row_mu: 1 }, u128::MAX, None, 0,
    )
    .await;
    let seen = limits.0.lock().unwrap().clone();
    let expected = [
        ("GetServiceEstimatedCost", SETTINGS_TIMEOUT),
        ("StartService", START_TIMEOUT),
        ("GetMetrics", RESOURCES_TIMEOUT),
        ("ModifyServiceSystemResources", RESOURCES_TIMEOUT),
        ("GetBalanceStatement", SETTINGS_TIMEOUT),
    ];
    let expected: Vec<_> = expected.iter().map(|(m, t)| (m.to_string(), Some(*t))).collect();
    assert_eq!(seen, expected);
}
