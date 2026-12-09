#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! Pigouvian congestion tolls, EIP-1559 multi-resource token base-fees, Pinhas Naor (1969)
//! M/M/1 queue admission thresholds, and Kelly (1998) proportional-fairness rate allocation.
//!
//! `pigou` prices scarce shared infrastructure across multi-agent fleets — TPM rate-limit quotas,
//! GPU KV-cache blocks, and concurrent tool slots — eliminating HTTP 429 retry storms while
//! emitting live composite token shadow prices (`lambda_t`) that plug directly into `kantor`.
//!
//! # Install
//!
//! ```sh
//! cargo add pigou
//! ```
//!
//! Python bindings are available via `pip install pigou` (`import pigou`).
//!
//! # Quickstart
//!
//! ```rust
//! use std::collections::BTreeMap;
//! use pigou::{AdmissionRequest, CongestionController, ResourceDimension, naor_toll};
//!
//! let dims = vec![
//!     ResourceDimension::new("input_tpm", 100_000.0, 0.80, 1e-6, 1.0, 0.125, Some(0.001)).unwrap(),
//!     ResourceDimension::new("kv_blocks", 512.0, 0.75, 1e-4, 50.0, 0.125, Some(0.05)).unwrap(),
//! ];
//! let mut ctrl = CongestionController::new(dims, 0.0005).unwrap();
//!
//! let reqs = vec![
//!     AdmissionRequest::new(
//!         "urgent_patch",
//!         25.0,
//!         BTreeMap::from([("input_tpm".into(), 4_000.0), ("kv_blocks".into(), 8.0)]),
//!         2.0,
//!     ).unwrap(),
//! ];
//! let res = ctrl.clear_epoch(&reqs, true).unwrap();
//! assert_eq!(res.admitted_ids, vec!["urgent_patch"]);
//!
//! let naor = naor_toll(9.5, 10.0, 12.0, 1.5).unwrap();
//! assert!(naor.optimal_threshold < naor.selfish_threshold);
//! ```

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const SNAP_PIGOU: &[u8; 4] = b"PG01";
const MAX_EXP_STEP: f64 = 20.0;
const KELLY_ITERS: usize = 72;
const TIE_EPS: f64 = 1e-12;

/// Typed errors returned by `pigou` constructors and mechanism solvers.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum PigouError {
    #[error("controller requires at least one resource dimension")]
    /// The controller was given no resource dimensions.
    EmptyDimensions,
    #[error("resource id must be non-empty")]
    /// A resource id is empty or only whitespace.
    EmptyResourceId,
    #[error("duplicate resource dimension id: '{0}'")]
    /// Two resource dimensions share this id.
    DuplicateResourceId(String),
    #[error("unknown resource dimension id: '{0}'")]
    /// This id does not name one of the controller's resource dimensions.
    UnknownResourceId(String),
    #[error("invalid capacity for '{id}': {value} (must be finite and > 0)")]
    /// Dimension `id` has a capacity `value` that is not finite and positive.
    InvalidCapacity {
        /// Dimension id.
        id: String,
        /// Capacity given.
        value: f64,
    },
    #[error("invalid target_utilization for '{id}': {value} (must be finite and in (0, 1))")]
    /// Dimension `id` has a target utilization `value` outside `(0, 1)`.
    InvalidTargetUtilization {
        /// Dimension id.
        id: String,
        /// Target utilization given.
        value: f64,
    },
    #[error("invalid price bounds for '{id}': min={min}, max={max} (must be finite with 0 < min <= max)")]
    /// Dimension `id` has price bounds that are not finite with `0 < min <= max`.
    InvalidPriceBounds {
        /// Dimension id.
        id: String,
        /// Minimum price given.
        min: f64,
        /// Maximum price given.
        max: f64,
    },
    #[error(
        "invalid initial_price for '{id}': {value} (must be finite and in [min_price, max_price])"
    )]
    /// Dimension `id` has an initial price `value` outside `[min_price, max_price]`.
    InvalidInitialPrice {
        /// Dimension id.
        id: String,
        /// Initial price given.
        value: f64,
    },
    #[error("invalid step_size for '{id}': {value} (must be finite and in (0, 2])")]
    /// Dimension `id` has a step size `value` outside `(0, 2]`.
    InvalidStepSize {
        /// Dimension id.
        id: String,
        /// Step size given.
        value: f64,
    },
    #[error("invalid base_token_price: {0} (must be finite and >= 0)")]
    /// `base_token_price` is NaN, infinite or negative. Holds the value.
    InvalidBaseTokenPrice(f64),
    #[error("invalid usage for '{id}': {value} (must be finite and >= 0)")]
    /// Reported usage `value` for dimension `id` is negative or not finite.
    InvalidUsage {
        /// Dimension id.
        id: String,
        /// Usage value given.
        value: f64,
    },
    #[error("request id must be non-empty")]
    /// A request id is empty or only whitespace.
    EmptyRequestId,
    #[error("duplicate request id: '{0}'")]
    /// Two requests in one call share this id.
    DuplicateRequestId(String),
    #[error("invalid value for request '{id}': {value} (must be finite and >= 0)")]
    /// Request `id` has a value that is negative or not finite.
    InvalidRequestValue {
        /// Request id.
        id: String,
        /// Request value given.
        value: f64,
    },
    #[error("invalid priority_tip for request '{id}': {value} (must be finite and >= 0)")]
    /// Request `id` has a priority tip that is negative or not finite.
    InvalidPriorityTip {
        /// Request id.
        id: String,
        /// Priority tip given.
        value: f64,
    },
    #[error(
        "invalid demand for request '{req_id}' on '{res_id}': {value} (must be finite and >= 0)"
    )]
    /// A request's demand on a resource is negative or not finite.
    InvalidDemand {
        /// The request id.
        req_id: String,
        /// The resource id.
        res_id: String,
        /// The demand given.
        value: f64,
    },
    #[error("invalid token weight for '{id}': {value} (must be finite and >= 0)")]
    /// A token weight for dimension `id` is negative or not finite.
    InvalidTokenWeight {
        /// Dimension id.
        id: String,
        /// Token weight given.
        value: f64,
    },
    #[error("invalid Naor queue parameter '{name}': {value} (must be finite and > 0)")]
    /// The Naor parameter `name` is not finite and positive.
    InvalidNaorParam {
        /// Parameter name.
        name: &'static str,
        /// Parameter value given.
        value: f64,
    },
    #[error("Kelly allocation requires at least one agent stream")]
    /// `kelly_allocate` was given no weights.
    EmptyKellyStreams,
    #[error("invalid Kelly capacity: {0} (must be finite and > 0)")]
    /// The Kelly capacity is not finite and positive. Holds the value.
    InvalidKellyCapacity(f64),
    #[error("invalid Kelly weight at index {index}: {value} (must be finite and > 0)")]
    /// The Kelly weight at `index` is not finite and positive.
    InvalidKellyWeight {
        /// Stream index.
        index: usize,
        /// Weight value given.
        value: f64,
    },
    #[error("invalid Kelly rate bounds at index {index}: min={min}, max={max} (must satisfy 0 <= min <= max, max > 0)")]
    /// The Kelly bounds at `index` do not satisfy `0 <= min <= max` with `max > 0`.
    InvalidKellyBounds {
        /// Stream index.
        index: usize,
        /// Minimum rate given.
        min: f64,
        /// Maximum rate given.
        max: f64,
    },
    #[error("Kelly minimum rate sum ({sum_min}) exceeds capacity ({capacity})")]
    /// The Kelly minimum rates sum to `sum_min`, more than `capacity`.
    InfeasibleKellyMinimums {
        /// Sum of minimum rates.
        sum_min: f64,
        /// Total capacity given.
        capacity: f64,
    },
    #[error("Kelly bounds length mismatch: weights={weights}, mins={mins}, maxs={maxs}")]
    /// The Kelly minimum or maximum rate list is not the same length as the weights.
    KellyLengthMismatch {
        /// Number of weights.
        weights: usize,
        /// Number of minimum rates.
        mins: usize,
        /// Number of maximum rates.
        maxs: usize,
    },
    #[error("invalid elasticity value: {0} (must be finite and > 0)")]
    /// A demand elasticity is not finite and positive. Holds the value.
    InvalidElasticityValue(f64),
    #[error("invalid step_size value: {0} (must be finite and > 0)")]
    /// A step size is not finite and positive. Holds the value.
    InvalidStepSizeValue(f64),
    #[error("missing demand elasticity for resource dimension: '{0}'")]
    /// `stability_report` has no elasticity for this dimension.
    MissingElasticity(String),
    #[error("tenant id must be non-empty")]
    /// A tenant id is empty or only whitespace.
    EmptyTenantId,
    #[error("invalid budget cap for tenant '{id}': {value} (must be finite and >= 0)")]
    /// Tenant `id` has a budget cap `value` that is negative or not finite.
    InvalidTenantBudget {
        /// Tenant id.
        id: String,
        /// Budget cap given.
        value: f64,
    },
    #[error("corrupted binary state snapshot: {0}")]
    /// A binary snapshot passed to `from_bytes` could not be decoded. Holds the reason.
    CorruptedSnapshot(&'static str),
}

#[derive(Debug, Clone, Copy, Default)]
struct NeumaierSum {
    sum: f64,
    comp: f64,
}

impl NeumaierSum {
    #[inline]
    fn add(&mut self, value: f64) {
        let t = self.sum + value;
        if self.sum.abs() >= value.abs() {
            self.comp += (self.sum - t) + value;
        } else {
            self.comp += (value - t) + self.sum;
        }
        self.sum = t;
    }

    #[inline]
    fn total(self) -> f64 {
        self.sum + self.comp
    }
}

/// Configuration of a scarce shared resource dimension (e.g. `input_tpm`, `kv_blocks`, `tool_slots`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceDimension {
    /// Unique, non-empty dimension id.
    pub id: String,
    /// Units of this resource available per epoch, finite and `> 0`.
    pub capacity: f64,
    /// Share of capacity the price loop steers usage toward, in `(0, 1)`.
    pub target_utilization: f64,
    /// Lowest price the loop can set, finite and `> 0`.
    pub min_price: f64,
    /// Highest price the loop can set, at least `min_price`.
    pub max_price: f64,
    /// Step size of the multiplicative price update, in `(0, 2]`.
    pub step_size: f64,
    /// Starting price, in `[min_price, max_price]`.
    pub initial_price: f64,
}

impl ResourceDimension {
    /// Construct and validate a [`ResourceDimension`].
    pub fn new(
        id: impl Into<String>,
        capacity: f64,
        target_utilization: f64,
        min_price: f64,
        max_price: f64,
        step_size: f64,
        initial_price: Option<f64>,
    ) -> Result<Self, PigouError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(PigouError::EmptyResourceId);
        }
        if !capacity.is_finite() || capacity <= 0.0 {
            return Err(PigouError::InvalidCapacity {
                id,
                value: capacity,
            });
        }
        if !target_utilization.is_finite() || !(0.0..1.0).contains(&target_utilization) {
            return Err(PigouError::InvalidTargetUtilization {
                id,
                value: target_utilization,
            });
        }
        if !min_price.is_finite()
            || !max_price.is_finite()
            || min_price <= 0.0
            || min_price > max_price
        {
            return Err(PigouError::InvalidPriceBounds {
                id,
                min: min_price,
                max: max_price,
            });
        }
        if !step_size.is_finite() || step_size <= 0.0 || step_size > 2.0 {
            return Err(PigouError::InvalidStepSize {
                id,
                value: step_size,
            });
        }
        let init = initial_price.unwrap_or(min_price);
        if !init.is_finite() || init < min_price || init > max_price {
            return Err(PigouError::InvalidInitialPrice { id, value: init });
        }
        Ok(Self {
            id,
            capacity,
            target_utilization,
            min_price,
            max_price,
            step_size,
            initial_price: init,
        })
    }

    /// Target load `target_utilization * capacity` at which base fees remain stationary.
    #[must_use]
    #[inline]
    pub fn target_load(&self) -> f64 {
        self.target_utilization * self.capacity
    }
}

/// Reason a candidate [`AdmissionRequest`] was rejected during epoch clearing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectionReason {
    /// Expected task value is strictly below the Pigouvian base congestion toll.
    BelowBaseFee,
    /// Single request exceeds the physical per-epoch capacity of a resource.
    ExceedsSingleEpochCapacity,
    /// Epoch residual capacity was exhausted by higher-priority requests.
    CapacityExhausted,
    /// Admitting the request would exceed its tenant's per-epoch budget cap.
    TenantBudgetExhausted,
}

impl RejectionReason {
    #[must_use]
    /// The reason's name as used in Python, such as `below_base_fee`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BelowBaseFee => "below_base_fee",
            Self::ExceedsSingleEpochCapacity => "exceeds_single_epoch_capacity",
            Self::CapacityExhausted => "capacity_exhausted",
            Self::TenantBudgetExhausted => "tenant_budget_exhausted",
        }
    }
}

/// Candidate multi-resource request submitted to [`CongestionController`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdmissionRequest {
    /// Unique, non-empty request id.
    pub id: String,
    /// Tenant (agent, team, or workload owner) charged for this request.
    /// Empty means untenanted: no per-tenant budget cap applies.
    #[serde(default)]
    pub tenant_id: String,
    /// What admitting the request is worth to its sender, finite and `>= 0`. A request worth less than its toll is rejected.
    pub value: f64,
    /// Units demanded per resource id, each finite and `>= 0`.
    pub demands: BTreeMap<String, f64>,
    /// Extra amount offered for priority, finite and `>= 0`. It is capped at the request's surplus and used to rank requests.
    pub priority_tip: f64,
}

impl AdmissionRequest {
    /// Construct and validate an [`AdmissionRequest`].
    pub fn new(
        id: impl Into<String>,
        value: f64,
        demands: BTreeMap<String, f64>,
        priority_tip: f64,
    ) -> Result<Self, PigouError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(PigouError::EmptyRequestId);
        }
        if !value.is_finite() || value < 0.0 {
            return Err(PigouError::InvalidRequestValue { id, value });
        }
        if !priority_tip.is_finite() || priority_tip < 0.0 {
            return Err(PigouError::InvalidPriorityTip {
                id,
                value: priority_tip,
            });
        }
        for (res_id, &d) in &demands {
            if !d.is_finite() || d < 0.0 {
                return Err(PigouError::InvalidDemand {
                    req_id: id,
                    res_id: res_id.clone(),
                    value: d,
                });
            }
        }
        Ok(Self {
            id,
            tenant_id: String::new(),
            value,
            demands,
            priority_tip,
        })
    }

    /// Construct and validate an [`AdmissionRequest`] owned by `tenant_id`.
    ///
    /// During [`CongestionController::clear_epoch`], the tenant's total
    /// admitted spend (base tolls plus effective tips) is capped by any
    /// budget registered via
    /// [`CongestionController::set_tenant_budget`].
    pub fn with_tenant(
        id: impl Into<String>,
        tenant_id: impl Into<String>,
        value: f64,
        demands: BTreeMap<String, f64>,
        priority_tip: f64,
    ) -> Result<Self, PigouError> {
        let tenant_id = tenant_id.into();
        if tenant_id.trim().is_empty() {
            return Err(PigouError::EmptyTenantId);
        }
        let mut req = Self::new(id, value, demands, priority_tip)?;
        req.tenant_id = tenant_id;
        Ok(req)
    }
}

/// Read-only evaluation or clearing outcome for a single [`AdmissionRequest`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdmissionDecision {
    /// The request this decision is for.
    pub request_id: String,
    /// Whether the request was admitted.
    pub admitted: bool,
    /// Sum over the request's demands of demand times current price.
    pub base_toll: f64,
    /// The tip actually charged, the priority tip capped at `value - base_toll`. 0 when rejected.
    pub effective_tip: f64,
    /// `base_toll` plus `effective_tip` when admitted, 0 when rejected.
    pub total_payment: f64,
    /// `value - base_toll` when admitted, 0 when rejected.
    pub net_surplus: f64,
    /// Why the request was rejected, or `None` when admitted.
    pub rejection_reason: Option<RejectionReason>,
}

/// Snapshot of current shadow prices and utilization across all managed dimensions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpochQuote {
    /// Number of epochs observed so far.
    pub epoch: u64,
    /// Current price per resource id.
    pub resource_prices: BTreeMap<String, f64>,
    /// Last observed usage divided by capacity, per resource id.
    pub utilizations: BTreeMap<String, f64>,
    /// `base_token_price` plus the sum of every resource price, unweighted. For weighted conversion use `kantor_shadow_price`.
    pub composite_token_price: f64,
    /// Highest value in `utilizations`.
    pub max_utilization: f64,
    /// Resources whose last utilization ran above their target utilization.
    pub overloaded_resources: Vec<String>,
}

/// Full outcome of [`CongestionController::clear_epoch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpochClearResult {
    /// The epoch this clear ran in, before prices advanced.
    pub epoch: u64,
    /// One decision per request, in input order.
    pub decisions: Vec<AdmissionDecision>,
    /// Ids of the admitted requests.
    pub admitted_ids: Vec<String>,
    /// Requests rejected because their value was below their toll.
    pub rejected_below_fee: usize,
    /// Requests rejected for capacity, either too large for one epoch or out of remaining capacity.
    pub rejected_capacity: usize,
    #[serde(default)]
    /// Requests rejected because their tenant's budget cap would be exceeded.
    pub rejected_tenant_budget: usize,
    /// Admitted usage per resource id, which drives the price update.
    pub admitted_usage: BTreeMap<String, f64>,
    /// Sum of the base tolls of admitted requests.
    pub total_base_tolls_burned: f64,
    /// Sum of the effective tips of admitted requests.
    pub total_tips_paid: f64,
    /// Sum of the values of admitted requests.
    pub realized_net_welfare: f64,
    /// The quote after prices were updated from `admitted_usage`.
    pub next_quote: EpochQuote,
}

/// Local stability class of one dimension's EIP-1559 price loop under a
/// constant-elasticity demand response.
///
/// The update `ln lambda_{t+1} = ln lambda_t + s * (u_t - T) / T` linearized
/// around its fixed point (usage = target) has multiplier `1 - s * eps`,
/// where `eps` is the demand elasticity `-(p / u) * du / dp` at the fixed
/// point. The loop converges iff `0 < s * eps < 2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStability {
    /// `s * eps <= 1`: convergence without overshoot (multiplier in `[0, 1)`).
    Monotone,
    /// `1 < s * eps < 2`: convergence with decaying sign-alternating
    /// overshoot (multiplier in `(-1, 0)`).
    DampedOscillation,
    /// `s * eps = 2`: multiplier `-1` in the linearized loop, a
    /// non-decaying period-2 cycle there. (In the nonlinear loop the
    /// exponential's curvature makes this exact gain weakly
    /// attracting: the displacement decays algebraically rather than
    /// sustaining a cycle.)
    MarginalPeriodTwo,
    /// `s * eps > 2`: multiplier below `-1`; the fixed point repels and the
    /// loop settles into a persistent limit cycle against the price clamps.
    Unstable,
}

impl StepStability {
    #[must_use]
    /// The class's name as used in Python, such as `monotone`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Monotone => "monotone",
            Self::DampedOscillation => "damped_oscillation",
            Self::MarginalPeriodTwo => "marginal_period_two",
            Self::Unstable => "unstable",
        }
    }

    /// Whether the linearized loop converges to its fixed point.
    #[must_use]
    pub const fn is_stable(self) -> bool {
        matches!(self, Self::Monotone | Self::DampedOscillation)
    }
}

fn validate_elasticity(elasticity: f64) -> Result<f64, PigouError> {
    if !elasticity.is_finite() || elasticity <= 0.0 {
        return Err(PigouError::InvalidElasticityValue(elasticity));
    }
    Ok(elasticity)
}

fn validate_step_size(step_size: f64) -> Result<f64, PigouError> {
    if !step_size.is_finite() || step_size <= 0.0 {
        return Err(PigouError::InvalidStepSizeValue(step_size));
    }
    Ok(step_size)
}

fn classify_gain(gain: f64) -> StepStability {
    if gain <= 1.0 + TIE_EPS {
        StepStability::Monotone
    } else if gain < 2.0 - TIE_EPS {
        StepStability::DampedOscillation
    } else if (gain - 2.0).abs() <= TIE_EPS {
        StepStability::MarginalPeriodTwo
    } else {
        StepStability::Unstable
    }
}

/// Classify the local stability of a price loop with the given `step_size`
/// facing demand with the given `elasticity` at the fixed point.
///
/// Boundary gains within `1e-12` of 1 or 2 are classified as the
/// boundary class (`Monotone` resp. `MarginalPeriodTwo`).
pub fn classify_step_size(step_size: f64, elasticity: f64) -> Result<StepStability, PigouError> {
    let gain = validate_step_size(step_size)? * validate_elasticity(elasticity)?;
    Ok(classify_gain(gain))
}

/// Largest step size that keeps the loop locally stable (exclusive bound):
/// `s < 2 / eps`. At `s = 2 / eps` the loop is marginal (period-2).
pub fn max_stable_step_size(elasticity: f64) -> Result<f64, PigouError> {
    let bound = 2.0 / validate_elasticity(elasticity)?;
    if bound.is_finite() {
        Ok(bound)
    } else {
        Err(PigouError::InvalidElasticityValue(elasticity))
    }
}

/// Largest step size that keeps convergence monotone (no overshoot):
/// `s <= 1 / eps`.
pub fn max_monotone_step_size(elasticity: f64) -> Result<f64, PigouError> {
    let bound = 1.0 / validate_elasticity(elasticity)?;
    if bound.is_finite() {
        Ok(bound)
    } else {
        Err(PigouError::InvalidElasticityValue(elasticity))
    }
}

/// Stability classification of one dimension at a stated demand elasticity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DimensionStability {
    /// The dimension this row describes.
    pub resource_id: String,
    /// The dimension's configured step size.
    pub step_size: f64,
    /// The demand elasticity given for it.
    pub elasticity: f64,
    /// Loop gain `step_size * elasticity`; stability requires `gain < 2`.
    pub gain: f64,
    /// Stability class of the loop at this gain.
    pub classification: StepStability,
    /// Largest step size that still converges at this elasticity, `2 / elasticity`.
    pub max_stable_step_size: f64,
    /// Largest step size that converges without overshoot at this elasticity, `1 / elasticity`.
    pub max_monotone_step_size: f64,
}

/// Multi-resource EIP-1559 / Kelly primal-dual shadow-price controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CongestionController {
    dimensions: Vec<ResourceDimension>,
    dim_index: BTreeMap<String, usize>,
    prices: Vec<f64>,
    last_utilizations: Vec<f64>,
    base_token_price: f64,
    epoch: u64,
    /// Per-tenant per-epoch spend caps (base tolls + effective tips).
    #[serde(default)]
    tenant_budgets: BTreeMap<String, f64>,
}

impl CongestionController {
    /// Create a new [`CongestionController`] over validated [`ResourceDimension`]s.
    pub fn new(
        dimensions: Vec<ResourceDimension>,
        base_token_price: f64,
    ) -> Result<Self, PigouError> {
        if dimensions.is_empty() {
            return Err(PigouError::EmptyDimensions);
        }
        if !base_token_price.is_finite() || base_token_price < 0.0 {
            return Err(PigouError::InvalidBaseTokenPrice(base_token_price));
        }

        let mut dim_index = BTreeMap::new();
        let mut prices = Vec::with_capacity(dimensions.len());
        for (idx, d) in dimensions.iter().enumerate() {
            ResourceDimension::new(
                &d.id,
                d.capacity,
                d.target_utilization,
                d.min_price,
                d.max_price,
                d.step_size,
                Some(d.initial_price),
            )?;
            if dim_index.insert(d.id.clone(), idx).is_some() {
                return Err(PigouError::DuplicateResourceId(d.id.clone()));
            }
            prices.push(d.initial_price);
        }
        let n = dimensions.len();
        Ok(Self {
            dimensions,
            dim_index,
            prices,
            last_utilizations: vec![0.0; n],
            base_token_price,
            epoch: 0,
            tenant_budgets: BTreeMap::new(),
        })
    }

    #[must_use]
    /// Number of epochs observed so far.
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    #[must_use]
    /// Base per-token price added to every composite price.
    pub const fn base_token_price(&self) -> f64 {
        self.base_token_price
    }

    #[must_use]
    /// The controller's resource dimensions, in construction order.
    pub fn dimensions(&self) -> &[ResourceDimension] {
        &self.dimensions
    }

    /// Current shadow price quote across all dimensions.
    #[must_use]
    pub fn quote(&self) -> EpochQuote {
        let mut resource_prices = BTreeMap::new();
        let mut utilizations = BTreeMap::new();
        let mut overloaded_resources = Vec::new();
        let mut comp = NeumaierSum::default();
        comp.add(self.base_token_price);
        let mut max_u = 0.0_f64;

        for (idx, dim) in self.dimensions.iter().enumerate() {
            let p = self.prices[idx];
            let u = self.last_utilizations[idx];
            resource_prices.insert(dim.id.clone(), p);
            utilizations.insert(dim.id.clone(), u);
            comp.add(p);
            if u > max_u {
                max_u = u;
            }
            if u > dim.target_utilization + TIE_EPS {
                overloaded_resources.push(dim.id.clone());
            }
        }

        EpochQuote {
            epoch: self.epoch,
            resource_prices,
            utilizations,
            composite_token_price: comp.total(),
            max_utilization: max_u,
            overloaded_resources,
        }
    }

    /// Compute the composite per-token shadow price `lambda_t = base_token_price + sum_r w_r * lambda_{r, t}`
    /// for direct injection into `kantor::ContextCompiler`.
    ///
    /// When `token_weights` is `None`, every dimension contributes weight `1.0` if its id is `"input_tpm"`
    /// or `"tokens"` (or all dimensions with weight `1.0` if neither exists). Passing an explicit map
    /// converts non-token dimensions (e.g. `1 / 256` KV blocks per token) cleanly into token units.
    pub fn kantor_shadow_price(
        &self,
        token_weights: Option<&BTreeMap<String, f64>>,
    ) -> Result<f64, PigouError> {
        let mut acc = NeumaierSum::default();
        acc.add(self.base_token_price);
        match token_weights {
            Some(weights) => {
                for (res_id, &w) in weights {
                    if !w.is_finite() || w < 0.0 {
                        return Err(PigouError::InvalidTokenWeight {
                            id: res_id.clone(),
                            value: w,
                        });
                    }
                    let Some(&idx) = self.dim_index.get(res_id) else {
                        return Err(PigouError::UnknownResourceId(res_id.clone()));
                    };
                    acc.add(w * self.prices[idx]);
                }
            }
            None => {
                for (idx, _) in self.dimensions.iter().enumerate() {
                    acc.add(self.prices[idx]);
                }
            }
        }
        Ok(acc.total())
    }

    /// Classify every dimension's price loop against stated demand
    /// elasticities.
    ///
    /// `elasticities` must carry exactly one entry per managed dimension:
    /// unknown ids are rejected and a missing dimension is an error, so a
    /// report can never silently omit a loop.
    pub fn stability_report(
        &self,
        elasticities: &BTreeMap<String, f64>,
    ) -> Result<Vec<DimensionStability>, PigouError> {
        for res_id in elasticities.keys() {
            if !self.dim_index.contains_key(res_id) {
                return Err(PigouError::UnknownResourceId(res_id.clone()));
            }
        }
        let mut report = Vec::with_capacity(self.dimensions.len());
        for dim in &self.dimensions {
            let Some(&elasticity) = elasticities.get(&dim.id) else {
                return Err(PigouError::MissingElasticity(dim.id.clone()));
            };
            let elasticity = validate_elasticity(elasticity)?;
            let gain = dim.step_size * elasticity;
            report.push(DimensionStability {
                resource_id: dim.id.clone(),
                step_size: dim.step_size,
                elasticity,
                gain,
                classification: classify_gain(gain),
                max_stable_step_size: 2.0 / elasticity,
                max_monotone_step_size: 1.0 / elasticity,
            });
        }
        Ok(report)
    }

    /// Register (or replace) a per-tenant per-epoch budget cap.
    ///
    /// The cap binds on total admitted spend (base tolls plus effective
    /// tips) summed over the tenant's requests within a single
    /// [`Self::clear_epoch`] call. Tenants without a registered budget,
    /// and requests with an empty `tenant_id`, are uncapped.
    pub fn set_tenant_budget(
        &mut self,
        tenant_id: impl Into<String>,
        cap: f64,
    ) -> Result<(), PigouError> {
        let tenant_id = tenant_id.into();
        if tenant_id.trim().is_empty() {
            return Err(PigouError::EmptyTenantId);
        }
        if !cap.is_finite() || cap < 0.0 {
            return Err(PigouError::InvalidTenantBudget {
                id: tenant_id,
                value: cap,
            });
        }
        self.tenant_budgets.insert(tenant_id, cap);
        Ok(())
    }

    /// The registered per-epoch budget cap for `tenant_id`, if any.
    #[must_use]
    pub fn tenant_budget(&self, tenant_id: &str) -> Option<f64> {
        self.tenant_budgets.get(tenant_id).copied()
    }

    /// Remove a tenant's budget cap, returning the previous cap if any.
    pub fn remove_tenant_budget(&mut self, tenant_id: &str) -> Option<f64> {
        self.tenant_budgets.remove(tenant_id)
    }

    /// All registered per-tenant budget caps.
    #[must_use]
    pub fn tenant_budgets(&self) -> &BTreeMap<String, f64> {
        &self.tenant_budgets
    }

    /// Observe realized resource usage for an epoch and update shadow prices via multiplicative
    /// EIP-1559 / Kelly primal-dual dynamics:
    /// `lambda_{r, t+1} = clamp(lambda_{r, t} * exp(step_size * (usage - target) / target), min, max)`.
    pub fn observe_epoch(
        &mut self,
        usage: &BTreeMap<String, f64>,
    ) -> Result<EpochQuote, PigouError> {
        for (res_id, &u) in usage {
            if !self.dim_index.contains_key(res_id) {
                return Err(PigouError::UnknownResourceId(res_id.clone()));
            }
            if !u.is_finite() || u < 0.0 {
                return Err(PigouError::InvalidUsage {
                    id: res_id.clone(),
                    value: u,
                });
            }
        }

        for (idx, dim) in self.dimensions.iter().enumerate() {
            let u = usage.get(&dim.id).copied().unwrap_or(0.0);
            self.last_utilizations[idx] = u / dim.capacity;
            let target = dim.target_load();
            let excess_ratio = (u - target) / target;
            let exponent = (dim.step_size * excess_ratio).clamp(-MAX_EXP_STEP, MAX_EXP_STEP);
            let updated = (self.prices[idx] * exponent.exp()).clamp(dim.min_price, dim.max_price);
            self.prices[idx] = updated;
        }
        self.epoch += 1;
        Ok(self.quote())
    }

    /// Evaluate a single [`AdmissionRequest`] against current shadow prices without mutating state.
    ///
    /// Tenant budget caps are not consulted here: they bind on epoch
    /// spend, which only [`Self::clear_epoch`] observes.
    pub fn evaluate_request(
        &self,
        request: &AdmissionRequest,
    ) -> Result<AdmissionDecision, PigouError> {
        AdmissionRequest::new(
            &request.id,
            request.value,
            request.demands.clone(),
            request.priority_tip,
        )?;
        let mut toll = NeumaierSum::default();
        let mut exceeds_cap = false;

        for (res_id, &d) in &request.demands {
            let Some(&idx) = self.dim_index.get(res_id) else {
                return Err(PigouError::UnknownResourceId(res_id.clone()));
            };
            if d > self.dimensions[idx].capacity + TIE_EPS {
                exceeds_cap = true;
            }
            toll.add(d * self.prices[idx]);
        }

        let base_toll = toll.total();
        if exceeds_cap {
            return Ok(AdmissionDecision {
                request_id: request.id.clone(),
                admitted: false,
                base_toll,
                effective_tip: 0.0,
                total_payment: 0.0,
                net_surplus: 0.0,
                rejection_reason: Some(RejectionReason::ExceedsSingleEpochCapacity),
            });
        }
        if request.value + TIE_EPS < base_toll {
            return Ok(AdmissionDecision {
                request_id: request.id.clone(),
                admitted: false,
                base_toll,
                effective_tip: 0.0,
                total_payment: 0.0,
                net_surplus: 0.0,
                rejection_reason: Some(RejectionReason::BelowBaseFee),
            });
        }

        let max_affordable_tip = (request.value - base_toll).max(0.0);
        let effective_tip = request.priority_tip.min(max_affordable_tip);
        let total_payment = base_toll + effective_tip;
        let net_surplus = request.value - base_toll;

        Ok(AdmissionDecision {
            request_id: request.id.clone(),
            admitted: true,
            base_toll,
            effective_tip,
            total_payment,
            net_surplus,
            rejection_reason: None,
        })
    }

    /// Clear a batch of candidate requests in a single epoch:
    /// 1. Sheds requests with `value < base_toll` (`BelowBaseFee`).
    /// 2. Ranks positive-surplus requests by normalized priority tip density (breaking ties by
    ///    `value - base_toll`, then input order) and greedily packs within hard `capacity` when
    ///    `enforce_hard_caps = true` (Roughgarden EIP-1559 block-cap sybil-safe rule).
    /// 3. Sheds requests whose tenant's admitted spend in this epoch would
    ///    exceed a registered budget cap (`TenantBudgetExhausted`); budget
    ///    rejections consume no capacity.
    /// 4. Advances epoch shadow prices using realized admitted usage (`admitted_usage > target_load`
    ///    drives base fees up; `admitted_usage < target_load` relaxes base fees down).
    pub fn clear_epoch(
        &mut self,
        requests: &[AdmissionRequest],
        enforce_hard_caps: bool,
    ) -> Result<EpochClearResult, PigouError> {
        let mut seen = BTreeSet::new();
        let n = requests.len();
        let m = self.dimensions.len();

        let mut base_tolls = vec![0.0_f64; n];
        let mut demand_mat = vec![0.0_f64; n * m];
        let mut exceeds_single = vec![false; n];

        for (i, req) in requests.iter().enumerate() {
            AdmissionRequest::new(&req.id, req.value, req.demands.clone(), req.priority_tip)?;
            if !seen.insert(req.id.clone()) {
                return Err(PigouError::DuplicateRequestId(req.id.clone()));
            }
            let mut toll = NeumaierSum::default();
            for (res_id, &d) in &req.demands {
                let Some(&idx) = self.dim_index.get(res_id) else {
                    return Err(PigouError::UnknownResourceId(res_id.clone()));
                };
                demand_mat[i * m + idx] = d;
                if enforce_hard_caps && d > self.dimensions[idx].capacity + TIE_EPS {
                    exceeds_single[i] = true;
                }
                toll.add(d * self.prices[idx]);
            }
            base_tolls[i] = toll.total();
        }

        let mut decisions: Vec<Option<AdmissionDecision>> = vec![None; n];
        let mut eligible: Vec<(usize, f64, f64)> = Vec::with_capacity(n);
        let mut rejected_below_fee = 0usize;
        let mut rejected_capacity = 0usize;
        let mut rejected_tenant_budget = 0usize;

        for i in 0..n {
            let toll = base_tolls[i];
            let val = requests[i].value;
            if exceeds_single[i] {
                rejected_capacity += 1;
                decisions[i] = Some(AdmissionDecision {
                    request_id: requests[i].id.clone(),
                    admitted: false,
                    base_toll: toll,
                    effective_tip: 0.0,
                    total_payment: 0.0,
                    net_surplus: 0.0,
                    rejection_reason: Some(RejectionReason::ExceedsSingleEpochCapacity),
                });
            } else if val + TIE_EPS < toll {
                rejected_below_fee += 1;
                decisions[i] = Some(AdmissionDecision {
                    request_id: requests[i].id.clone(),
                    admitted: false,
                    base_toll: toll,
                    effective_tip: 0.0,
                    total_payment: 0.0,
                    net_surplus: 0.0,
                    rejection_reason: Some(RejectionReason::BelowBaseFee),
                });
            } else {
                let surplus = (val - toll).max(0.0);
                let eff_tip = requests[i].priority_tip.min(surplus);
                // Normalized capacity footprint across dimensions so multi-resource tips are unit-free.
                let mut norm_load = 0.0_f64;
                for (k, dim) in self.dimensions.iter().enumerate() {
                    norm_load += demand_mat[i * m + k] / dim.capacity;
                }
                let tip_density = if norm_load > 0.0 {
                    eff_tip / norm_load
                } else {
                    f64::INFINITY
                };
                let surplus_density = if norm_load > 0.0 {
                    surplus / norm_load
                } else {
                    f64::INFINITY
                };
                eligible.push((i, tip_density, surplus_density));
            }
        }

        eligible.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });

        let mut used = vec![0.0_f64; m];
        let mut admitted_flags = vec![false; n];
        let mut tenant_spend: BTreeMap<&str, f64> = BTreeMap::new();
        let mut total_base_tolls = NeumaierSum::default();
        let mut total_tips = NeumaierSum::default();
        let mut realized_welfare = NeumaierSum::default();

        for (i, _, _) in eligible {
            let mut fits = true;
            if enforce_hard_caps {
                for k in 0..m {
                    if used[k] + demand_mat[i * m + k] > self.dimensions[k].capacity + TIE_EPS {
                        fits = false;
                        break;
                    }
                }
            }

            let toll = base_tolls[i];
            let surplus = (requests[i].value - toll).max(0.0);
            let eff_tip = requests[i].priority_tip.min(surplus);
            let payment = toll + eff_tip;
            let tenant = requests[i].tenant_id.as_str();
            let over_budget = !tenant.is_empty()
                && self.tenant_budgets.get(tenant).is_some_and(|&cap| {
                    tenant_spend.get(tenant).copied().unwrap_or(0.0) + payment > cap + TIE_EPS
                });
            if fits && !over_budget {
                for k in 0..m {
                    used[k] += demand_mat[i * m + k];
                }
                admitted_flags[i] = true;
                if !tenant.is_empty() {
                    *tenant_spend.entry(tenant).or_insert(0.0) += payment;
                }
                total_base_tolls.add(toll);
                total_tips.add(eff_tip);
                realized_welfare.add(requests[i].value);
                decisions[i] = Some(AdmissionDecision {
                    request_id: requests[i].id.clone(),
                    admitted: true,
                    base_toll: toll,
                    effective_tip: eff_tip,
                    total_payment: payment,
                    net_surplus: surplus,
                    rejection_reason: None,
                });
            } else if !fits {
                rejected_capacity += 1;
                decisions[i] = Some(AdmissionDecision {
                    request_id: requests[i].id.clone(),
                    admitted: false,
                    base_toll: toll,
                    effective_tip: 0.0,
                    total_payment: 0.0,
                    net_surplus: 0.0,
                    rejection_reason: Some(RejectionReason::CapacityExhausted),
                });
            } else {
                rejected_tenant_budget += 1;
                decisions[i] = Some(AdmissionDecision {
                    request_id: requests[i].id.clone(),
                    admitted: false,
                    base_toll: toll,
                    effective_tip: 0.0,
                    total_payment: 0.0,
                    net_surplus: 0.0,
                    rejection_reason: Some(RejectionReason::TenantBudgetExhausted),
                });
            }
        }

        let current_epoch = self.epoch;
        let mut admitted_usage = BTreeMap::new();
        for (k, dim) in self.dimensions.iter().enumerate() {
            admitted_usage.insert(dim.id.clone(), used[k]);
        }
        let next_quote = self.observe_epoch(&admitted_usage)?;

        let mut admitted_ids = Vec::new();
        let mut final_decisions = Vec::with_capacity(n);
        for (i, dec_opt) in decisions.into_iter().enumerate() {
            if admitted_flags[i] {
                admitted_ids.push(requests[i].id.clone());
            }
            final_decisions.push(dec_opt.expect("every request receives a decision"));
        }

        Ok(EpochClearResult {
            epoch: current_epoch,
            decisions: final_decisions,
            admitted_ids,
            rejected_below_fee,
            rejected_capacity,
            rejected_tenant_budget,
            admitted_usage,
            total_base_tolls_burned: total_base_tolls.total(),
            total_tips_paid: total_tips.total(),
            realized_net_welfare: realized_welfare.total(),
            next_quote,
        })
    }

    /// Serialize controller state deterministically into a portable binary snapshot.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(SNAP_PIGOU);
        write_f64(&mut buf, self.base_token_price);
        write_u64(&mut buf, self.epoch);
        write_u64(&mut buf, self.dimensions.len() as u64);
        for (idx, d) in self.dimensions.iter().enumerate() {
            write_str(&mut buf, &d.id);
            write_f64(&mut buf, d.capacity);
            write_f64(&mut buf, d.target_utilization);
            write_f64(&mut buf, d.min_price);
            write_f64(&mut buf, d.max_price);
            write_f64(&mut buf, d.step_size);
            write_f64(&mut buf, d.initial_price);
            write_f64(&mut buf, self.prices[idx]);
            write_f64(&mut buf, self.last_utilizations[idx]);
        }
        write_u64(&mut buf, self.tenant_budgets.len() as u64);
        for (tenant_id, &cap) in &self.tenant_budgets {
            write_str(&mut buf, tenant_id);
            write_f64(&mut buf, cap);
        }
        buf
    }

    /// Restore controller state from a binary snapshot produced by [`Self::to_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PigouError> {
        let mut cur = 0usize;
        if bytes.len() < 4 || &bytes[0..4] != SNAP_PIGOU {
            return Err(PigouError::CorruptedSnapshot("invalid magic header"));
        }
        cur += 4;
        let base_token_price = read_f64(bytes, &mut cur)?;
        let epoch = read_u64(bytes, &mut cur)?;
        let count = usize::try_from(read_u64(bytes, &mut cur)?)
            .map_err(|_| PigouError::CorruptedSnapshot("dimension count overflow"))?;
        if count == 0 || count > 10_000 {
            return Err(PigouError::CorruptedSnapshot("invalid dimension count"));
        }
        if count.saturating_mul(64) > bytes.len().saturating_sub(cur) {
            return Err(PigouError::CorruptedSnapshot(
                "dimension count exceeds remaining bytes",
            ));
        }

        let mut dimensions = Vec::with_capacity(count);
        let mut prices = Vec::with_capacity(count);
        let mut last_utilizations = Vec::with_capacity(count);
        for _ in 0..count {
            let id = read_str(bytes, &mut cur)?;
            let capacity = read_f64(bytes, &mut cur)?;
            let target_utilization = read_f64(bytes, &mut cur)?;
            let min_price = read_f64(bytes, &mut cur)?;
            let max_price = read_f64(bytes, &mut cur)?;
            let step_size = read_f64(bytes, &mut cur)?;
            let initial_price = read_f64(bytes, &mut cur)?;
            let price = read_f64(bytes, &mut cur)?;
            let util = read_f64(bytes, &mut cur)?;

            let dim = ResourceDimension::new(
                id,
                capacity,
                target_utilization,
                min_price,
                max_price,
                step_size,
                Some(initial_price),
            )?;
            if !price.is_finite() || price < dim.min_price || price > dim.max_price {
                return Err(PigouError::CorruptedSnapshot("price out of bounds"));
            }
            if !util.is_finite() || util < 0.0 {
                return Err(PigouError::CorruptedSnapshot("invalid utilization"));
            }
            dimensions.push(dim);
            prices.push(price);
            last_utilizations.push(util);
        }
        // Tenant budgets are a trailing section: snapshots written before
        // they existed end right after the dimensions and load with no caps.
        let mut tenant_budgets = BTreeMap::new();
        if cur < bytes.len() {
            let budget_count = usize::try_from(read_u64(bytes, &mut cur)?)
                .map_err(|_| PigouError::CorruptedSnapshot("tenant budget count overflow"))?;
            if budget_count > 100_000 {
                return Err(PigouError::CorruptedSnapshot("invalid tenant budget count"));
            }
            if budget_count.saturating_mul(16) > bytes.len().saturating_sub(cur) {
                return Err(PigouError::CorruptedSnapshot(
                    "tenant budget count exceeds remaining bytes",
                ));
            }
            for _ in 0..budget_count {
                let tenant_id = read_str(bytes, &mut cur)?;
                let cap = read_f64(bytes, &mut cur)?;
                if tenant_id.trim().is_empty() || !cap.is_finite() || cap < 0.0 {
                    return Err(PigouError::CorruptedSnapshot("invalid tenant budget"));
                }
                if tenant_budgets.insert(tenant_id, cap).is_some() {
                    return Err(PigouError::CorruptedSnapshot("duplicate tenant budget"));
                }
            }
        }
        if cur != bytes.len() {
            return Err(PigouError::CorruptedSnapshot("trailing bytes"));
        }

        let mut ctrl = Self::new(dimensions, base_token_price)?;
        ctrl.epoch = epoch;
        ctrl.prices = prices;
        ctrl.last_utilizations = last_utilizations;
        ctrl.tenant_budgets = tenant_budgets;
        Ok(ctrl)
    }
}

/// Exact Pinhas Naor (1969) M/M/1 queue admission schedule and Pigouvian entry toll.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NaorSchedule {
    /// Queue length past which arrivals should be turned away to maximize total welfare.
    pub optimal_threshold: u64,
    /// Queue length self-interested arrivals would accept, `floor(service_reward * service_rate / waiting_cost)`.
    pub selfish_threshold: u64,
    /// Midpoint of `toll_low` and `toll_high`, 0 when no toll is needed.
    pub optimal_toll: f64,
    /// Lowest entry toll that stops self-interested arrivals at `optimal_threshold`.
    pub toll_low: f64,
    /// Highest entry toll that stops self-interested arrivals at `optimal_threshold`.
    pub toll_high: f64,
    /// Steady-state welfare per unit time with the cap at `optimal_threshold`.
    pub social_welfare_optimal: f64,
    /// Steady-state welfare per unit time with the cap at `selfish_threshold`.
    pub social_welfare_selfish: f64,
    /// `social_welfare_optimal` minus `social_welfare_selfish`, never below 0.
    pub deadweight_loss_recovered: f64,
}

#[inline]
fn mm1n_metrics(arrival_rate: f64, service_rate: f64, n: u64) -> (f64, f64) {
    if n == 0 {
        return (1.0, 0.0);
    }
    let rho = arrival_rate / service_rate;
    let nf = n as f64;
    let np1 = (n + 1) as f64;

    if (rho - 1.0).abs() <= 1e-7 {
        // Second-order exact Taylor expansion around rho = 1 avoids 0/0 cancellation.
        let d = rho - 1.0;
        let p_block = (1.0 / np1) * (1.0 + 0.5 * nf * d + (nf * (2.0 * nf - 1.0) / 12.0) * d * d);
        let mean_len = 0.5 * nf + (nf * (nf + 2.0) / 12.0) * d;
        (p_block.clamp(0.0, 1.0), mean_len.max(0.0))
    } else if rho < 1.0 {
        let ln_rho = rho.ln();
        let q_n = (nf * ln_rho).exp();
        let q_np1 = (np1 * ln_rho).exp();
        let denom = 1.0 - q_np1;
        let p_block = ((1.0 - rho) * q_n / denom).clamp(0.0, 1.0);
        let mean_len = ((rho / (1.0 - rho)) - (np1 * q_np1 / denom)).max(0.0);
        (p_block, mean_len)
    } else {
        // State-reversal symmetry k -> n - k maps rho > 1 to r = 1/rho < 1 with zero overflow.
        let r = 1.0 / rho;
        let ln_r = r.ln();
        let s_np1 = (np1 * ln_r).exp();
        let denom = 1.0 - s_np1;
        let p_block = ((1.0 - r) / denom).clamp(0.0, 1.0);
        let mean_len = (nf - (r / (1.0 - r)) + (np1 * s_np1 / denom)).max(0.0);
        (p_block, mean_len)
    }
}

#[inline]
fn naor_welfare(
    arrival_rate: f64,
    service_rate: f64,
    service_reward: f64,
    waiting_cost: f64,
    n: u64,
) -> f64 {
    let (p_block, mean_len) = mm1n_metrics(arrival_rate, service_rate, n);
    service_reward * arrival_rate * (1.0 - p_block) - waiting_cost * mean_len
}

/// Compute the exact Pinhas Naor (1969) M/M/1 social-welfare-maximizing queue admission cutoff
/// `n_soc <= n_self` and Pigouvian congestion entry toll `tau*`.
///
/// An arriving task receives gross reward `service_reward` (`R > 0`) upon completion and incurs
/// delay cost `waiting_cost` (`c_w > 0`) per unit sojourn time in an M/M/1 server with arrival
/// rate `arrival_rate` (`Lambda > 0`) and service rate `service_rate` (`mu > 0`).
pub fn naor_toll(
    arrival_rate: f64,
    service_rate: f64,
    service_reward: f64,
    waiting_cost: f64,
) -> Result<NaorSchedule, PigouError> {
    if !arrival_rate.is_finite() || arrival_rate <= 0.0 {
        return Err(PigouError::InvalidNaorParam {
            name: "arrival_rate",
            value: arrival_rate,
        });
    }
    if !service_rate.is_finite() || service_rate <= 0.0 {
        return Err(PigouError::InvalidNaorParam {
            name: "service_rate",
            value: service_rate,
        });
    }
    if !service_reward.is_finite() || service_reward <= 0.0 {
        return Err(PigouError::InvalidNaorParam {
            name: "service_reward",
            value: service_reward,
        });
    }
    if !waiting_cost.is_finite() || waiting_cost <= 0.0 {
        return Err(PigouError::InvalidNaorParam {
            name: "waiting_cost",
            value: waiting_cost,
        });
    }

    let ratio = (service_reward * service_rate) / waiting_cost;
    let n_self = (ratio.floor().max(0.0) as u64).min(10_000_000);

    // By Naor (1969), discrete marginal welfare W(n) - W(n-1) is strictly decreasing in n,
    // so binary search on [0, n_self] finds the exact global maximum in O(log n_self).
    let mut lo = 0u64;
    let mut hi = n_self;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let w_mid = naor_welfare(
            arrival_rate,
            service_rate,
            service_reward,
            waiting_cost,
            mid,
        );
        let w_next = naor_welfare(
            arrival_rate,
            service_rate,
            service_reward,
            waiting_cost,
            mid + 1,
        );
        if w_next > w_mid + TIE_EPS {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let n_soc = lo;
    let w_soc = naor_welfare(
        arrival_rate,
        service_rate,
        service_reward,
        waiting_cost,
        n_soc,
    );
    let w_self = naor_welfare(
        arrival_rate,
        service_rate,
        service_reward,
        waiting_cost,
        n_self,
    );

    let step_delay_cost = waiting_cost / service_rate;
    let (toll_low, toll_high, optimal_toll) = if n_soc == 0 {
        let t_min = service_reward;
        (t_min, t_min + step_delay_cost, t_min)
    } else if n_soc >= n_self {
        (
            0.0,
            (service_reward - (n_soc as f64) * step_delay_cost).max(0.0),
            0.0,
        )
    } else {
        let t_low = (service_reward - ((n_soc + 1) as f64) * step_delay_cost).max(0.0);
        let t_high = (service_reward - (n_soc as f64) * step_delay_cost).max(t_low);
        (t_low, t_high, 0.5 * (t_low + t_high))
    };

    Ok(NaorSchedule {
        optimal_threshold: n_soc,
        selfish_threshold: n_self,
        optimal_toll,
        toll_low,
        toll_high,
        social_welfare_optimal: w_soc,
        social_welfare_selfish: w_self,
        deadweight_loss_recovered: (w_soc - w_self).max(0.0),
    })
}

/// Result of [`kelly_allocate`] constrained proportional-fairness rate allocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KellyAllocation {
    /// Rate per stream, in the order of the weights.
    pub rates: Vec<f64>,
    /// Price on capacity at the optimum. Each rate is its weight divided by this price, clamped to its bounds. 0 when every maximum fits within capacity.
    pub shadow_price: f64,
    /// Sum of `rates`.
    pub total_allocated: f64,
    /// `sum(w_i * ln(rate_i))` at the allocation.
    pub social_log_welfare: f64,
}

/// Solve Kelly, Maulloo & Tan (1998) constrained proportional-fairness rate allocation:
/// `max_x sum_i w_i ln(x_i)` subject to `sum_i x_i <= capacity` and `min_i <= x_i <= max_i`.
pub fn kelly_allocate(
    weights: &[f64],
    capacity: f64,
    min_rates: Option<&[f64]>,
    max_rates: Option<&[f64]>,
) -> Result<KellyAllocation, PigouError> {
    if weights.is_empty() {
        return Err(PigouError::EmptyKellyStreams);
    }
    if !capacity.is_finite() || capacity <= 0.0 {
        return Err(PigouError::InvalidKellyCapacity(capacity));
    }
    let n = weights.len();
    if let Some(mins) = min_rates {
        if mins.len() != n {
            return Err(PigouError::KellyLengthMismatch {
                weights: n,
                mins: mins.len(),
                maxs: max_rates.map_or(n, <[f64]>::len),
            });
        }
    }
    if let Some(maxs) = max_rates {
        if maxs.len() != n {
            return Err(PigouError::KellyLengthMismatch {
                weights: n,
                mins: min_rates.map_or(n, <[f64]>::len),
                maxs: maxs.len(),
            });
        }
    }

    let mut mins_vec = vec![0.0_f64; n];
    let mut maxs_vec = vec![capacity; n];
    let mut sum_min = NeumaierSum::default();
    let mut sum_max = NeumaierSum::default();
    let mut sum_w = NeumaierSum::default();

    for i in 0..n {
        let w = weights[i];
        if !w.is_finite() || w <= 0.0 {
            return Err(PigouError::InvalidKellyWeight { index: i, value: w });
        }
        let lo = min_rates.map_or(0.0, |m| m[i]);
        let hi = max_rates.map_or(capacity, |m| m[i]);
        if !lo.is_finite() || !hi.is_finite() || lo < 0.0 || lo > hi || hi <= 0.0 {
            return Err(PigouError::InvalidKellyBounds {
                index: i,
                min: lo,
                max: hi,
            });
        }
        mins_vec[i] = lo;
        maxs_vec[i] = hi.min(capacity);
        sum_min.add(lo);
        sum_max.add(maxs_vec[i]);
        sum_w.add(w);
    }

    if sum_min.total() > capacity + TIE_EPS {
        return Err(PigouError::InfeasibleKellyMinimums {
            sum_min: sum_min.total(),
            capacity,
        });
    }

    // If upper bounds do not even saturate capacity, everyone gets their upper bound at lambda* = 0.
    if sum_max.total() <= capacity + TIE_EPS {
        let mut welfare = NeumaierSum::default();
        let mut total = NeumaierSum::default();
        for i in 0..n {
            total.add(maxs_vec[i]);
            welfare.add(weights[i] * maxs_vec[i].ln());
        }
        return Ok(KellyAllocation {
            rates: maxs_vec,
            shadow_price: 0.0,
            total_allocated: total.total(),
            social_log_welfare: welfare.total(),
        });
    }

    // Otherwise sum_i clamp(w_i / lambda, min_i, max_i) = capacity is continuous and strictly
    // decreasing on active intervals. Bracket [lambda_lo, lambda_hi] tightly and bisect.
    let mut lambda_lo = f64::INFINITY;
    let mut lambda_hi = 0.0_f64;
    for i in 0..n {
        let hi_cand = if mins_vec[i] > 0.0 {
            weights[i] / mins_vec[i]
        } else {
            sum_w.total() / (capacity - sum_min.total()).max(1e-15)
        };
        if hi_cand > lambda_hi {
            lambda_hi = hi_cand;
        }
        let lo_cand = weights[i] / maxs_vec[i];
        if lo_cand < lambda_lo {
            lambda_lo = lo_cand;
        }
    }
    lambda_lo = lambda_lo.min(sum_w.total() / capacity) * 0.5;
    lambda_hi *= 2.0;

    for _ in 0..KELLY_ITERS {
        let mid = 0.5 * (lambda_lo + lambda_hi);
        let mut s = NeumaierSum::default();
        for i in 0..n {
            s.add((weights[i] / mid).clamp(mins_vec[i], maxs_vec[i]));
        }
        if s.total() > capacity {
            lambda_lo = mid;
        } else {
            lambda_hi = mid;
        }
    }

    let lambda_star = 0.5 * (lambda_lo + lambda_hi);
    let mut rates = Vec::with_capacity(n);
    let mut total = NeumaierSum::default();
    let mut welfare = NeumaierSum::default();
    for i in 0..n {
        let r = (weights[i] / lambda_star).clamp(mins_vec[i], maxs_vec[i]);
        rates.push(r);
        total.add(r);
        welfare.add(weights[i] * r.max(1e-300).ln());
    }

    Ok(KellyAllocation {
        rates,
        shadow_price: lambda_star,
        total_allocated: total.total(),
        social_log_welfare: welfare.total(),
    })
}

#[inline]
fn write_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_f64(buf: &mut Vec<u8>, v: f64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_str(buf: &mut Vec<u8>, s: &str) {
    write_u64(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

#[inline]
fn read_u64(bytes: &[u8], cur: &mut usize) -> Result<u64, PigouError> {
    if *cur + 8 > bytes.len() {
        return Err(PigouError::CorruptedSnapshot("unexpected EOF reading u64"));
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*cur..*cur + 8]);
    *cur += 8;
    Ok(u64::from_le_bytes(arr))
}

#[inline]
fn read_f64(bytes: &[u8], cur: &mut usize) -> Result<f64, PigouError> {
    if *cur + 8 > bytes.len() {
        return Err(PigouError::CorruptedSnapshot("unexpected EOF reading f64"));
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*cur..*cur + 8]);
    *cur += 8;
    Ok(f64::from_le_bytes(arr))
}

#[inline]
fn read_str(bytes: &[u8], cur: &mut usize) -> Result<String, PigouError> {
    let len = read_u64(bytes, cur)? as usize;
    if len > 1_000_000 || *cur + len > bytes.len() {
        return Err(PigouError::CorruptedSnapshot("invalid string length"));
    }
    let s = std::str::from_utf8(&bytes[*cur..*cur + len])
        .map_err(|_| PigouError::CorruptedSnapshot("invalid UTF-8 string"))?
        .to_owned();
    *cur += len;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    fn rand_u01(seed: u64) -> f64 {
        ((splitmix64(seed) >> 11) as f64) / ((1u64 << 53) as f64)
    }

    #[test]
    fn eip1559_stationary_at_target_and_monotone_in_load() {
        let dim =
            ResourceDimension::new("tpm", 100_000.0, 0.80, 1e-6, 100.0, 0.125, Some(0.01)).unwrap();
        let mut ctrl = CongestionController::new(vec![dim], 0.0005).unwrap();

        // Exact target load (80,000) leaves base fee invariant.
        let q1 = ctrl
            .observe_epoch(&BTreeMap::from([("tpm".into(), 80_000.0)]))
            .unwrap();
        assert!((q1.resource_prices["tpm"] - 0.01).abs() < 1e-15);

        // Full block (100,000 > 80,000) increases base fee by exp(0.125 * 0.25).
        let q2 = ctrl
            .observe_epoch(&BTreeMap::from([("tpm".into(), 100_000.0)]))
            .unwrap();
        let expected = 0.01 * (0.125_f64 * 0.25).exp();
        assert!((q2.resource_prices["tpm"] - expected).abs() < 1e-15);

        // Idle block (0 < 80,000) relaxes base fee by exp(-0.125).
        let q3 = ctrl
            .observe_epoch(&BTreeMap::from([("tpm".into(), 0.0)]))
            .unwrap();
        assert!(q3.resource_prices["tpm"] < q2.resource_prices["tpm"]);
    }

    #[test]
    fn naor_exact_threshold_and_rho_continuity() {
        // Check Naor (1969) classic overloaded regime: Lambda = 12, mu = 10, R = 15, c_w = 10 -> n_self = 15
        let sched = naor_toll(12.0, 10.0, 15.0, 10.0).unwrap();
        assert_eq!(sched.selfish_threshold, 15);
        assert!(sched.optimal_threshold < sched.selfish_threshold);
        assert!(sched.social_welfare_optimal > sched.social_welfare_selfish);

        // Verify optimality against exhaustive brute force over 0..=30
        for n in 0..=30 {
            let wn = naor_welfare(12.0, 10.0, 15.0, 10.0, n);
            assert!(sched.social_welfare_optimal >= wn - 1e-11);
        }

        // Verify smooth continuity across rho = 1.0 singularity
        let left = naor_toll(9.999_999_9, 10.0, 12.0, 1.5).unwrap();
        let exact = naor_toll(10.0, 10.0, 12.0, 1.5).unwrap();
        let right = naor_toll(10.000_000_1, 10.0, 12.0, 1.5).unwrap();
        assert!((left.social_welfare_optimal - exact.social_welfare_optimal).abs() < 1e-5);
        assert!((right.social_welfare_optimal - exact.social_welfare_optimal).abs() < 1e-5);
    }

    #[test]
    fn kelly_water_filling_and_kkt_optimality() {
        let alloc = kelly_allocate(
            &[10.0, 30.0, 60.0],
            100.0,
            Some(&[15.0, 5.0, 5.0]),
            Some(&[50.0, 50.0, 45.0]),
        )
        .unwrap();
        assert!((alloc.total_allocated - 100.0).abs() < 1e-9);
        // Stream 0 hits lower bound 15.0; Stream 2 hits upper bound 45.0; Stream 1 gets residual 40.0!
        assert!((alloc.rates[0] - 15.0).abs() < 1e-7);
        assert!((alloc.rates[1] - 40.0).abs() < 1e-7);
        assert!((alloc.rates[2] - 45.0).abs() < 1e-7);
    }

    #[test]
    fn snapshot_roundtrip_and_property_fuzzing() {
        let dims = vec![
            ResourceDimension::new("tpm", 50_000.0, 0.75, 1e-5, 10.0, 0.15, Some(0.002)).unwrap(),
            ResourceDimension::new("slots", 8.0, 0.75, 1e-3, 100.0, 0.20, Some(0.25)).unwrap(),
        ];
        let mut ctrl = CongestionController::new(dims, 0.0001).unwrap();

        for step in 0..200u64 {
            let mut reqs = Vec::new();
            for j in 0..12u64 {
                let s = step * 100 + j;
                let val = 0.5 + 40.0 * rand_u01(s);
                let tpm = 1_000.0 + 9_000.0 * rand_u01(s + 10_000);
                let tip = 5.0 * rand_u01(s + 20_000);
                reqs.push(
                    AdmissionRequest::new(
                        format!("r_{step}_{j}"),
                        val,
                        BTreeMap::from([("tpm".into(), tpm), ("slots".into(), 1.0)]),
                        tip,
                    )
                    .unwrap(),
                );
            }
            let out = ctrl.clear_epoch(&reqs, true).unwrap();
            assert!(out.admitted_usage["tpm"] <= 50_000.0 + 1e-9);
            assert!(out.admitted_usage["slots"] <= 8.0 + 1e-9);
            for d in &out.decisions {
                if d.admitted {
                    assert!(d.net_surplus >= -1e-12);
                    assert!(d.total_payment <= d.base_toll + d.net_surplus + 1e-12);
                }
            }
        }

        let snap = ctrl.to_bytes();
        let restored = CongestionController::from_bytes(&snap).unwrap();
        assert_eq!(ctrl, restored);
    }
}
