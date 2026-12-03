#![warn(missing_docs)]
//! Python bindings for `pigou` multi-resource congestion tolls, Kelly water-filling, and Naor queue pricing.

use std::collections::BTreeMap;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyTuple};

use ::pigou as core;

fn to_py_err(err: core::PigouError) -> PyErr {
    PyValueError::new_err(err.to_string())
}

/// Capacity, target utilization, price bounds, and step size for one congested resource.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct ResourceDimension {
    pub(crate) inner: core::ResourceDimension,
}

#[pymethods]
impl ResourceDimension {
    #[new]
    #[pyo3(signature = (id, capacity, target_utilization=0.80, min_price=1e-6, max_price=1e6, step_size=0.125, initial_price=None))]
    fn new(
        id: String,
        capacity: f64,
        target_utilization: f64,
        min_price: f64,
        max_price: f64,
        step_size: f64,
        initial_price: Option<f64>,
    ) -> PyResult<Self> {
        let inner = core::ResourceDimension::new(
            id,
            capacity,
            target_utilization,
            min_price,
            max_price,
            step_size,
            initial_price,
        )
        .map_err(to_py_err)?;
        Ok(Self { inner })
    }

    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[getter]
    fn capacity(&self) -> f64 {
        self.inner.capacity
    }

    #[getter]
    fn target_utilization(&self) -> f64 {
        self.inner.target_utilization
    }

    #[getter]
    fn min_price(&self) -> f64 {
        self.inner.min_price
    }

    #[getter]
    fn max_price(&self) -> f64 {
        self.inner.max_price
    }

    #[getter]
    fn step_size(&self) -> f64 {
        self.inner.step_size
    }

    #[getter]
    fn initial_price(&self) -> f64 {
        self.inner.initial_price
    }

    fn __repr__(&self) -> String {
        format!(
            "ResourceDimension(id={:?}, capacity={}, target_utilization={}, initial_price={})",
            self.inner.id,
            self.inner.capacity,
            self.inner.target_utilization,
            self.inner.initial_price
        )
    }
}

/// Multi-resource demand vector, gross value, priority tip, and optional tenant id.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct AdmissionRequest {
    pub(crate) inner: core::AdmissionRequest,
}

#[pymethods]
impl AdmissionRequest {
    #[new]
    #[pyo3(signature = (id, value, demands, priority_tip=0.0, tenant_id=None))]
    fn new(
        id: String,
        value: f64,
        demands: BTreeMap<String, f64>,
        priority_tip: f64,
        tenant_id: Option<String>,
    ) -> PyResult<Self> {
        let inner = match tenant_id {
            Some(tenant_id) => {
                core::AdmissionRequest::with_tenant(id, tenant_id, value, demands, priority_tip)
            }
            None => core::AdmissionRequest::new(id, value, demands, priority_tip),
        }
        .map_err(to_py_err)?;
        Ok(Self { inner })
    }

    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[getter]
    fn tenant_id(&self) -> &str {
        &self.inner.tenant_id
    }

    #[getter]
    fn value(&self) -> f64 {
        self.inner.value
    }

    #[getter]
    fn demands(&self) -> BTreeMap<String, f64> {
        self.inner.demands.clone()
    }

    #[getter]
    fn priority_tip(&self) -> f64 {
        self.inner.priority_tip
    }

    fn __repr__(&self) -> String {
        format!(
            "AdmissionRequest(id={:?}, value={}, priority_tip={})",
            self.inner.id, self.inner.value, self.inner.priority_tip
        )
    }
}

/// Per-request admission verdict, toll, tip, net utility, and rejection reason.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct AdmissionDecision {
    inner: core::AdmissionDecision,
}

#[pymethods]
impl AdmissionDecision {
    #[getter]
    fn request_id(&self) -> &str {
        &self.inner.request_id
    }

    #[getter]
    fn admitted(&self) -> bool {
        self.inner.admitted
    }

    #[getter]
    fn base_toll(&self) -> f64 {
        self.inner.base_toll
    }

    #[getter]
    fn effective_tip(&self) -> f64 {
        self.inner.effective_tip
    }

    #[getter]
    fn total_payment(&self) -> f64 {
        self.inner.total_payment
    }

    #[getter]
    fn net_surplus(&self) -> f64 {
        self.inner.net_surplus
    }

    #[getter]
    fn rejection_reason(&self) -> Option<&'static str> {
        self.inner
            .rejection_reason
            .map(core::RejectionReason::as_str)
    }

    fn __repr__(&self) -> String {
        format!(
            "AdmissionDecision(request_id={:?}, admitted={}, base_toll={:.6}, rejection_reason={:?})",
            self.inner.request_id,
            self.inner.admitted,
            self.inner.base_toll,
            self.rejection_reason()
        )
    }
}

/// Current resource prices, implied token shadow price, and per-dimension overload ratios.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct EpochQuote {
    inner: core::EpochQuote,
}

#[pymethods]
impl EpochQuote {
    #[getter]
    fn epoch(&self) -> u64 {
        self.inner.epoch
    }

    #[getter]
    fn resource_prices(&self) -> BTreeMap<String, f64> {
        self.inner.resource_prices.clone()
    }

    #[getter]
    fn utilizations(&self) -> BTreeMap<String, f64> {
        self.inner.utilizations.clone()
    }

    #[getter]
    fn composite_token_price(&self) -> f64 {
        self.inner.composite_token_price
    }

    #[getter]
    fn max_utilization(&self) -> f64 {
        self.inner.max_utilization
    }

    #[getter]
    fn overloaded_resources(&self) -> Vec<String> {
        self.inner.overloaded_resources.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "EpochQuote(epoch={}, composite_token_price={:.6}, max_utilization={:.4})",
            self.inner.epoch, self.inner.composite_token_price, self.inner.max_utilization
        )
    }
}

/// Batch admission decisions, resource usage, tolls burned, tips, welfare, and updated quote.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct EpochClearResult {
    inner: core::EpochClearResult,
}

#[pymethods]
impl EpochClearResult {
    #[getter]
    fn epoch(&self) -> u64 {
        self.inner.epoch
    }

    #[getter]
    fn decisions(&self) -> Vec<AdmissionDecision> {
        self.inner
            .decisions
            .iter()
            .cloned()
            .map(|inner| AdmissionDecision { inner })
            .collect()
    }

    #[getter]
    fn admitted_ids(&self) -> Vec<String> {
        self.inner.admitted_ids.clone()
    }

    #[getter]
    fn rejected_below_fee(&self) -> usize {
        self.inner.rejected_below_fee
    }

    #[getter]
    fn rejected_capacity(&self) -> usize {
        self.inner.rejected_capacity
    }

    #[getter]
    fn rejected_tenant_budget(&self) -> usize {
        self.inner.rejected_tenant_budget
    }

    #[getter]
    fn admitted_usage(&self) -> BTreeMap<String, f64> {
        self.inner.admitted_usage.clone()
    }

    #[getter]
    fn total_base_tolls_burned(&self) -> f64 {
        self.inner.total_base_tolls_burned
    }

    #[getter]
    fn total_tips_paid(&self) -> f64 {
        self.inner.total_tips_paid
    }

    #[getter]
    fn realized_net_welfare(&self) -> f64 {
        self.inner.realized_net_welfare
    }

    #[getter]
    fn next_quote(&self) -> EpochQuote {
        EpochQuote {
            inner: self.inner.next_quote.clone(),
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "EpochClearResult(epoch={}, admitted={}, rejected_below_fee={}, rejected_capacity={}, welfare={:.4})",
            self.inner.epoch,
            self.inner.admitted_ids.len(),
            self.inner.rejected_below_fee,
            self.inner.rejected_capacity,
            self.inner.realized_net_welfare
        )
    }
}

/// Stateful multi-resource EIP-1559 congestion toll and admission controller.
#[pyclass(module = "pigou._pigou")]
pub struct CongestionController {
    inner: core::CongestionController,
}

#[pymethods]
impl CongestionController {
    #[new]
    #[pyo3(signature = (dimensions, base_token_price=0.0))]
    fn new(dimensions: Vec<ResourceDimension>, base_token_price: f64) -> PyResult<Self> {
        let core_dims = dimensions.into_iter().map(|d| d.inner).collect();
        let inner =
            core::CongestionController::new(core_dims, base_token_price).map_err(to_py_err)?;
        Ok(Self { inner })
    }

    #[getter]
    fn epoch(&self) -> u64 {
        self.inner.epoch()
    }

    #[getter]
    fn base_token_price(&self) -> f64 {
        self.inner.base_token_price()
    }

    fn quote(&self) -> EpochQuote {
        EpochQuote {
            inner: self.inner.quote(),
        }
    }

    #[pyo3(signature = (token_weights=None))]
    fn kantor_shadow_price(&self, token_weights: Option<BTreeMap<String, f64>>) -> PyResult<f64> {
        self.inner
            .kantor_shadow_price(token_weights.as_ref())
            .map_err(to_py_err)
    }

    fn observe_epoch(&mut self, usage: BTreeMap<String, f64>) -> PyResult<EpochQuote> {
        let q = self.inner.observe_epoch(&usage).map_err(to_py_err)?;
        Ok(EpochQuote { inner: q })
    }

    fn stability_report(
        &self,
        elasticities: BTreeMap<String, f64>,
    ) -> PyResult<Vec<DimensionStability>> {
        let report = self
            .inner
            .stability_report(&elasticities)
            .map_err(to_py_err)?;
        Ok(report
            .into_iter()
            .map(|inner| DimensionStability { inner })
            .collect())
    }

    fn set_tenant_budget(&mut self, tenant_id: String, cap: f64) -> PyResult<()> {
        self.inner
            .set_tenant_budget(tenant_id, cap)
            .map_err(to_py_err)
    }

    fn tenant_budget(&self, tenant_id: &str) -> Option<f64> {
        self.inner.tenant_budget(tenant_id)
    }

    fn remove_tenant_budget(&mut self, tenant_id: &str) -> Option<f64> {
        self.inner.remove_tenant_budget(tenant_id)
    }

    fn tenant_budgets(&self) -> BTreeMap<String, f64> {
        self.inner.tenant_budgets().clone()
    }

    fn evaluate_request(&self, request: &AdmissionRequest) -> PyResult<AdmissionDecision> {
        let d = self
            .inner
            .evaluate_request(&request.inner)
            .map_err(to_py_err)?;
        Ok(AdmissionDecision { inner: d })
    }

    #[pyo3(signature = (requests, enforce_hard_caps=true))]
    fn clear_epoch(
        &mut self,
        py: Python<'_>,
        requests: Vec<AdmissionRequest>,
        enforce_hard_caps: bool,
    ) -> PyResult<EpochClearResult> {
        let core_reqs: Vec<core::AdmissionRequest> =
            requests.into_iter().map(|r| r.inner).collect();
        let res = py
            .detach(|| self.inner.clear_epoch(&core_reqs, enforce_hard_caps))
            .map_err(to_py_err)?;
        Ok(EpochClearResult { inner: res })
    }

    fn to_bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.inner.to_bytes())
    }

    #[staticmethod]
    fn from_bytes(bytes: &[u8]) -> PyResult<Self> {
        let inner = core::CongestionController::from_bytes(bytes).map_err(to_py_err)?;
        Ok(Self { inner })
    }

    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        let cls = py.get_type::<Self>();
        let from_bytes = cls.getattr("from_bytes")?;
        let payload = PyBytes::new(py, &self.inner.to_bytes());
        Ok((from_bytes, PyTuple::new(py, [payload.into_any()])?))
    }

    fn __repr__(&self) -> String {
        format!(
            "CongestionController(epoch={}, dimensions={}, base_token_price={})",
            self.inner.epoch(),
            self.inner.dimensions().len(),
            self.inner.base_token_price()
        )
    }
}

/// Optimal admission threshold, entry toll, and social welfare for an `M/M/1` queue.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct NaorSchedule {
    inner: core::NaorSchedule,
}

#[pymethods]
impl NaorSchedule {
    #[getter]
    fn optimal_threshold(&self) -> u64 {
        self.inner.optimal_threshold
    }

    #[getter]
    fn selfish_threshold(&self) -> u64 {
        self.inner.selfish_threshold
    }

    #[getter]
    fn optimal_toll(&self) -> f64 {
        self.inner.optimal_toll
    }

    #[getter]
    fn toll_low(&self) -> f64 {
        self.inner.toll_low
    }

    #[getter]
    fn toll_high(&self) -> f64 {
        self.inner.toll_high
    }

    #[getter]
    fn social_welfare_optimal(&self) -> f64 {
        self.inner.social_welfare_optimal
    }

    #[getter]
    fn social_welfare_selfish(&self) -> f64 {
        self.inner.social_welfare_selfish
    }

    #[getter]
    fn deadweight_loss_recovered(&self) -> f64 {
        self.inner.deadweight_loss_recovered
    }

    fn __repr__(&self) -> String {
        format!(
            "NaorSchedule(optimal_threshold={}, selfish_threshold={}, optimal_toll={:.4}, dwl_recovered={:.4})",
            self.inner.optimal_threshold,
            self.inner.selfish_threshold,
            self.inner.optimal_toll,
            self.inner.deadweight_loss_recovered
        )
    }
}

/// Weighted proportional-fair rate allocation within per-stream min/max bounds.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct KellyAllocation {
    inner: core::KellyAllocation,
}

#[pymethods]
impl KellyAllocation {
    #[getter]
    fn rates(&self) -> Vec<f64> {
        self.inner.rates.clone()
    }

    #[getter]
    fn shadow_price(&self) -> f64 {
        self.inner.shadow_price
    }

    #[getter]
    fn total_allocated(&self) -> f64 {
        self.inner.total_allocated
    }

    #[getter]
    fn social_log_welfare(&self) -> f64 {
        self.inner.social_log_welfare
    }

    fn __repr__(&self) -> String {
        format!(
            "KellyAllocation(shadow_price={:.6}, total_allocated={:.4})",
            self.inner.shadow_price, self.inner.total_allocated
        )
    }
}

/// Closed-loop discrete-time stability gain and step-size bound for one resource dimension.
#[pyclass(module = "pigou._pigou", frozen, from_py_object)]
#[derive(Clone)]
pub struct DimensionStability {
    inner: core::DimensionStability,
}

#[pymethods]
impl DimensionStability {
    #[getter]
    fn resource_id(&self) -> &str {
        &self.inner.resource_id
    }

    #[getter]
    fn step_size(&self) -> f64 {
        self.inner.step_size
    }

    #[getter]
    fn elasticity(&self) -> f64 {
        self.inner.elasticity
    }

    #[getter]
    fn gain(&self) -> f64 {
        self.inner.gain
    }

    #[getter]
    fn classification(&self) -> &'static str {
        self.inner.classification.as_str()
    }

    #[getter]
    fn max_stable_step_size(&self) -> f64 {
        self.inner.max_stable_step_size
    }

    #[getter]
    fn max_monotone_step_size(&self) -> f64 {
        self.inner.max_monotone_step_size
    }

    fn __repr__(&self) -> String {
        format!(
            "DimensionStability(resource_id={:?}, gain={:.4}, classification={:?})",
            self.inner.resource_id,
            self.inner.gain,
            self.inner.classification.as_str()
        )
    }
}

#[pyfunction]
fn classify_step_size(step_size: f64, elasticity: f64) -> PyResult<&'static str> {
    let class = core::classify_step_size(step_size, elasticity).map_err(to_py_err)?;
    Ok(class.as_str())
}

#[pyfunction]
fn max_stable_step_size(elasticity: f64) -> PyResult<f64> {
    core::max_stable_step_size(elasticity).map_err(to_py_err)
}

#[pyfunction]
fn max_monotone_step_size(elasticity: f64) -> PyResult<f64> {
    core::max_monotone_step_size(elasticity).map_err(to_py_err)
}

#[pyfunction]
fn naor_toll(
    arrival_rate: f64,
    service_rate: f64,
    service_reward: f64,
    waiting_cost: f64,
) -> PyResult<NaorSchedule> {
    let inner = core::naor_toll(arrival_rate, service_rate, service_reward, waiting_cost)
        .map_err(to_py_err)?;
    Ok(NaorSchedule { inner })
}

#[pyfunction]
#[pyo3(signature = (weights, capacity, min_rates=None, max_rates=None))]
fn kelly_allocate(
    py: Python<'_>,
    weights: Vec<f64>,
    capacity: f64,
    min_rates: Option<Vec<f64>>,
    max_rates: Option<Vec<f64>>,
) -> PyResult<KellyAllocation> {
    let inner = py
        .detach(|| {
            core::kelly_allocate(
                &weights,
                capacity,
                min_rates.as_deref(),
                max_rates.as_deref(),
            )
        })
        .map_err(to_py_err)?;
    Ok(KellyAllocation { inner })
}

#[pymodule]
fn _pigou(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<ResourceDimension>()?;
    m.add_class::<AdmissionRequest>()?;
    m.add_class::<AdmissionDecision>()?;
    m.add_class::<EpochQuote>()?;
    m.add_class::<EpochClearResult>()?;
    m.add_class::<CongestionController>()?;
    m.add_class::<NaorSchedule>()?;
    m.add_class::<KellyAllocation>()?;
    m.add_class::<DimensionStability>()?;
    m.add_function(wrap_pyfunction!(naor_toll, m)?)?;
    m.add_function(wrap_pyfunction!(kelly_allocate, m)?)?;
    m.add_function(wrap_pyfunction!(classify_step_size, m)?)?;
    m.add_function(wrap_pyfunction!(max_stable_step_size, m)?)?;
    m.add_function(wrap_pyfunction!(max_monotone_step_size, m)?)?;
    Ok(())
}
