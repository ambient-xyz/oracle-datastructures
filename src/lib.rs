use anchor_lang::prelude::*;

/// Maximum number of tool requests a single oracle job may record.
///
/// This value is used twice: as the `#[max_len]` hint that sizes
/// `completed_requests_arr` inside the account, and as the runtime bound checked by
/// [`validate_max_requests`]. `#[max_len]` only reserves space — it is a *layout* hint and emits no
/// checks whatsoever — so before this crate exposed validation nothing stopped a caller from storing
/// `max_requests = 200` in the account and later pushing more entries than the account could hold.
pub const MAX_REQUESTS: usize = 50;

/// Smallest accepted value for `ToolOracleRequestAccount::max_requests`.
///
/// Zero is rejected because a job that may make no tool requests can never make progress. Exactly
/// one is accepted: the field's original comment said "Must be >1 and < MAX_REQUESTS", but those
/// strict bounds contradict the `#[max_len(MAX_REQUESTS)]` sizing (a vector of exactly
/// `MAX_REQUESTS` entries fits) and would have rejected the legitimate single-tool-call case. The
/// enforced range is therefore inclusive on both ends.
pub const MIN_REQUESTS: u8 = 1;

/// Maximum byte length of every inline string in this crate.
///
/// Anchor's `InitSpace` reserves `4 + max_len` bytes for a `String`, so the bound is a **byte**
/// bound, not a character count; a 40-character string of 3-byte UTF-8 code points overflows a
/// `max_len(100)` field. The constant is referenced from the `#[max_len]` attributes below so the
/// reserved space and the validated bound can never drift apart.
pub const MAX_INLINE_STRING_LEN: usize = 100;

// `max_requests` is a `u8`, so a `MAX_REQUESTS` above 255 would be unrepresentable and every
// comparison against it would silently become vacuous. Fail the build instead.
const _: () = assert!(
    MAX_REQUESTS <= u8::MAX as usize,
    "MAX_REQUESTS must fit in the u8 `max_requests` field"
);
const _: () = assert!(
    MAX_REQUESTS >= MIN_REQUESTS as usize,
    "MAX_REQUESTS must not be below MIN_REQUESTS"
);

declare_id!("721QWDeUzVL77UCzCFHsVGCMBVup8GsAMPaD2YvWvw97");

#[derive(InitSpace, AnchorSerialize, AnchorDeserialize, Eq, PartialEq)]
#[error_code]
pub enum FaultCode {
    #[msg("Invalid max requests specified")]
    RequestedInvalidMaxRequests,
    #[msg("Invalid state transition - request must be in Requested state to be claimed")]
    InvalidStateTransition,
    #[msg("Job request must be in Started state to submit intermediate input")]
    InvalidStateForInput,
    #[msg("Only the assigned worker can submit intermediate input")]
    UnauthorizedWorker,
    #[msg("Insufficient funds in job request account")]
    InsufficientFunds,
    #[msg("Job request must be in Started state to submit failure")]
    InvalidStateForFailure,
    #[msg("The provided prompt account was invalid.")]
    PromptIdInvalid,
    #[msg("Failed to fetch the context specified in input.")]
    FailedContextFetch,
    #[msg("Failed to store the for an output.")]
    FailedContextStore,
    #[msg("Request was already claimed")]
    AlreadyClaimed,
    #[msg("Inference failed.")]
    InferenceFailed,
    #[msg("Job request must be in Started state to submit success")]
    InvalidStateForSuccess,
    #[msg("Output is too large for the allocated account")]
    OutputTooLarge,
    #[msg("Failed to store intermediate result on-chain")]
    FailedIntermediateResultSubmission,
    #[msg("The provided output_filter did not compile to a regex.")]
    FailedRegexCompile,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Eq, PartialEq, InitSpace)]
pub struct CompletedRequest {
    pub job_request_id: Pubkey,
    pub context_id: [u8; 16],
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Eq, PartialEq, InitSpace)]
#[repr(u8)]
pub enum ToolOracleRequestState {
    Requested = 0,
    Started {
        worker: Pubkey,
        #[max_len(MAX_REQUESTS)]
        completed_requests_arr: Vec<CompletedRequest>,
    } = 1,
    Completed {
        #[max_len(MAX_REQUESTS)]
        completed_requests_arr: Vec<CompletedRequest>,
        output: AccountOrString,
    } = 2,
    Failed {
        // This should *probably* be a enum with well-defined
        // error conditions.
        reason: FaultCode,
        #[max_len(MAX_REQUESTS)]
        completed_requests_arr: Vec<CompletedRequest>,
    } = 3,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Eq, PartialEq, InitSpace)]
#[repr(u8)]
pub enum AccountOrString {
    /// An external account for large amounts of text.
    Account(Pubkey),
    /// In-line storage for small amounts of text
    Direct(#[max_len(MAX_INLINE_STRING_LEN)] String),
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Eq, PartialEq, InitSpace)]
#[repr(u8)]
pub enum ToolOracleRequestInput {
    /// An external account whose data will be used as the prompt source. Useful for larger queries
    Account(Pubkey),
    /// In-line storage for small prompts
    Direct(#[max_len(MAX_INLINE_STRING_LEN)] String),
    /// Context reference. It is a sha256 hash
    /// used for content-addressable storage and available for
    /// request at http://storage.ambient.xyz/<hash>.
    /// If specified, the contents are prepended to the context
    /// of the inference requests made, truncated to the max context
    Context([u8; 16]),
    /* TODO(ngp): enable this later
    /// A conversations uses a context ID and includes a new prompt to be appended to the fetched
    /// context as a user message.
    Conversation {
        context: [u8; 16],
        prompt: AccountOrString,
    },
    */
}

#[account]
#[derive(Debug, InitSpace)]
pub struct ToolOracleRequestAccount {
    pub state: ToolOracleRequestState,
    // The initial prompt to feed into the LLM. May be a in-line string
    // or an Account on-chain
    pub initial_prompt: ToolOracleRequestInput,
    // The maximum number of requests the Oracle is allowed to make.
    // Must be within `MIN_REQUESTS..=MAX_REQUESTS`; enforced by
    // `ToolOracleRequestAccount::validate`, not by `#[max_len]`.
    pub max_requests: u8,
    // A regex to apply to the final output before writing to the
    // output account.
    #[max_len(MAX_INLINE_STRING_LEN)]
    pub output_filter: Option<String>,
}

/// Outcome of the pure validation helpers in this crate.
///
/// `anchor_lang::prelude::*` re-exports a *one-parameter* `Result<T>` alias whose error type is fixed
/// to `anchor_lang::error::Error`, which shadows `core::result::Result` for the rest of this module.
/// Spelling the fallible signatures through this alias keeps them unambiguous and keeps the concrete
/// [`FaultCode`] visible to callers, instead of erasing it into a generic Anchor error.
pub type ValidationResult<T = ()> = core::result::Result<T, FaultCode>;

/// Checks that `max_requests` is representable and within the space actually reserved for
/// `completed_requests_arr`.
///
/// `#[max_len(MAX_REQUESTS)]` reserves room for `MAX_REQUESTS` entries but generates no check, so an
/// unvalidated `max_requests` above that bound is a promise the account cannot keep: the oracle
/// performs the extra calls, does the work, and only fails when the serialized state no longer fits.
/// Rejecting the value up front turns a mid-job failure into an argument error.
///
/// Returns [`FaultCode`] rather than `anchor_lang::Result` so the bound can be checked (and unit
/// tested) off-chain without an Anchor context. Inside an instruction handler the `?` operator
/// converts it, because `#[error_code]` provides `From<FaultCode> for anchor_lang::error::Error`.
pub fn validate_max_requests(max_requests: u8) -> ValidationResult {
    if max_requests < MIN_REQUESTS || usize::from(max_requests) > MAX_REQUESTS {
        return Err(FaultCode::RequestedInvalidMaxRequests);
    }
    Ok(())
}

/// Checks an inline string against the space reserved by `#[max_len(MAX_INLINE_STRING_LEN)]`.
///
/// The comparison is on `len()` (bytes) because that is what Anchor reserves; using `chars().count()`
/// would accept multi-byte strings that overflow the account.
fn validate_inline_string(value: &str) -> ValidationResult {
    if value.len() > MAX_INLINE_STRING_LEN {
        return Err(FaultCode::OutputTooLarge);
    }
    Ok(())
}

impl AccountOrString {
    /// Fallible constructor for the inline variant. Prefer it over building `Direct` directly so the
    /// length bound cannot be bypassed.
    pub fn direct(value: String) -> ValidationResult<Self> {
        validate_inline_string(&value)?;
        Ok(Self::Direct(value))
    }

    pub fn validate(&self) -> ValidationResult {
        match self {
            Self::Account(_) => Ok(()),
            Self::Direct(value) => validate_inline_string(value),
        }
    }
}

impl ToolOracleRequestInput {
    /// Fallible constructor for the inline variant. See [`AccountOrString::direct`].
    pub fn direct(value: String) -> ValidationResult<Self> {
        validate_inline_string(&value)?;
        Ok(Self::Direct(value))
    }

    pub fn validate(&self) -> ValidationResult {
        match self {
            Self::Account(_) | Self::Context(_) => Ok(()),
            Self::Direct(value) => validate_inline_string(value),
        }
    }
}

impl ToolOracleRequestState {
    /// The recorded tool requests, or an empty slice for states that carry none.
    ///
    /// Every variant that has the vector spells the field name identically, so callers previously had
    /// to repeat a four-arm `match` to read it and it was easy to forget one arm.
    pub fn completed_requests(&self) -> &[CompletedRequest] {
        match self {
            Self::Requested => &[],
            Self::Started {
                completed_requests_arr,
                ..
            }
            | Self::Completed {
                completed_requests_arr,
                ..
            }
            | Self::Failed {
                completed_requests_arr,
                ..
            } => completed_requests_arr,
        }
    }

    /// Checks that the recorded requests fit the reserved space and that any inline output does too.
    pub fn validate(&self) -> ValidationResult {
        if self.completed_requests().len() > MAX_REQUESTS {
            return Err(FaultCode::RequestedInvalidMaxRequests);
        }
        if let Self::Completed { output, .. } = self {
            output.validate()?;
        }
        Ok(())
    }
}

impl ToolOracleRequestAccount {
    /// Validates every cross-field invariant this account is expected to hold.
    ///
    /// Call this after deserializing and before serializing: `#[max_len]` sizes the account but
    /// enforces nothing, so without an explicit check an out-of-range `max_requests`, an oversized
    /// inline prompt, an oversized `output_filter` or a `completed_requests_arr` longer than the
    /// reserved capacity all pass silently until a later write fails or truncates.
    pub fn validate(&self) -> ValidationResult {
        validate_max_requests(self.max_requests)?;
        self.initial_prompt.validate()?;
        self.state.validate()?;
        if let Some(filter) = &self.output_filter {
            validate_inline_string(filter)?;
        }
        // The number of requests already recorded must not exceed the budget this job was created
        // with, not merely the global maximum.
        if self.state.completed_requests().len() > usize::from(self.max_requests) {
            return Err(FaultCode::RequestedInvalidMaxRequests);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    // This crate previously shipped with no tests at all: every bound was expressed only as an
    // `#[max_len]` layout hint or a prose comment, so nothing detected the fact that none of them
    // were enforced.
    use super::{
        AccountOrString, CompletedRequest, FaultCode, MAX_INLINE_STRING_LEN, MAX_REQUESTS,
        MIN_REQUESTS, ToolOracleRequestAccount, ToolOracleRequestInput, ToolOracleRequestState,
        validate_max_requests,
    };
    use anchor_lang::Space;
    use anchor_lang::prelude::Pubkey;

    fn completed(count: usize) -> Vec<CompletedRequest> {
        (0..count)
            .map(|_| CompletedRequest {
                job_request_id: Pubkey::default(),
                context_id: [0u8; 16],
            })
            .collect()
    }

    fn account(max_requests: u8, state: ToolOracleRequestState) -> ToolOracleRequestAccount {
        ToolOracleRequestAccount {
            state,
            initial_prompt: ToolOracleRequestInput::Direct("hello".to_owned()),
            max_requests,
            output_filter: None,
        }
    }

    #[test]
    fn max_requests_is_bounded_on_both_ends() {
        // Zero can never make progress.
        assert_eq!(
            validate_max_requests(0),
            Err(FaultCode::RequestedInvalidMaxRequests)
        );
        // Both ends of the documented range are legal.
        assert!(validate_max_requests(MIN_REQUESTS).is_ok());
        assert!(validate_max_requests(MAX_REQUESTS as u8).is_ok());
        // One past the reserved capacity, and the largest representable value, are not.
        assert_eq!(
            validate_max_requests(MAX_REQUESTS as u8 + 1),
            Err(FaultCode::RequestedInvalidMaxRequests)
        );
        assert_eq!(
            validate_max_requests(u8::MAX),
            Err(FaultCode::RequestedInvalidMaxRequests)
        );
    }

    #[test]
    fn inline_string_bound_is_measured_in_bytes_not_characters() {
        let ascii = "a".repeat(MAX_INLINE_STRING_LEN);
        assert!(AccountOrString::direct(ascii).is_ok());

        // 34 characters, 102 bytes: a character-based check would have accepted this and overflowed
        // the 4 + 100 bytes Anchor reserves.
        let multibyte = "€".repeat(34);
        assert_eq!(multibyte.chars().count(), 34);
        assert!(multibyte.len() > MAX_INLINE_STRING_LEN);
        assert_eq!(
            AccountOrString::direct(multibyte.clone()),
            Err(FaultCode::OutputTooLarge)
        );
        assert_eq!(
            ToolOracleRequestInput::direct(multibyte),
            Err(FaultCode::OutputTooLarge)
        );
    }

    #[test]
    fn completed_requests_is_readable_from_every_state() {
        assert!(ToolOracleRequestState::Requested.completed_requests().is_empty());
        assert_eq!(
            ToolOracleRequestState::Started {
                worker: Pubkey::default(),
                completed_requests_arr: completed(2),
            }
            .completed_requests()
            .len(),
            2
        );
        assert_eq!(
            ToolOracleRequestState::Completed {
                completed_requests_arr: completed(3),
                output: AccountOrString::Account(Pubkey::default()),
            }
            .completed_requests()
            .len(),
            3
        );
        assert_eq!(
            ToolOracleRequestState::Failed {
                reason: FaultCode::InferenceFailed,
                completed_requests_arr: completed(4),
            }
            .completed_requests()
            .len(),
            4
        );
    }

    #[test]
    fn state_longer_than_the_reserved_capacity_is_rejected() {
        let state = ToolOracleRequestState::Started {
            worker: Pubkey::default(),
            completed_requests_arr: completed(MAX_REQUESTS + 1),
        };
        assert_eq!(
            state.validate(),
            Err(FaultCode::RequestedInvalidMaxRequests)
        );
    }

    #[test]
    fn recorded_requests_may_not_exceed_the_per_job_budget() {
        // Within the global maximum but past what this particular job was created with: the check
        // that only looked at MAX_REQUESTS would have let this through.
        let acct = account(
            2,
            ToolOracleRequestState::Started {
                worker: Pubkey::default(),
                completed_requests_arr: completed(3),
            },
        );
        assert_eq!(
            acct.validate(),
            Err(FaultCode::RequestedInvalidMaxRequests)
        );

        let acct = account(
            3,
            ToolOracleRequestState::Started {
                worker: Pubkey::default(),
                completed_requests_arr: completed(3),
            },
        );
        assert!(acct.validate().is_ok());
    }

    #[test]
    fn oversized_output_filter_is_rejected() {
        let mut acct = account(1, ToolOracleRequestState::Requested);
        acct.output_filter = Some("x".repeat(MAX_INLINE_STRING_LEN + 1));
        assert_eq!(acct.validate(), Err(FaultCode::OutputTooLarge));
    }

    #[test]
    fn oversized_inline_prompt_is_rejected() {
        let mut acct = account(1, ToolOracleRequestState::Requested);
        acct.initial_prompt =
            ToolOracleRequestInput::Direct("x".repeat(MAX_INLINE_STRING_LEN + 1));
        assert_eq!(acct.validate(), Err(FaultCode::OutputTooLarge));
    }

    #[test]
    fn init_space_matches_the_declared_bounds() {
        // 32-byte pubkey + 16-byte context id, with no padding in the borsh layout.
        assert_eq!(CompletedRequest::INIT_SPACE, 48);
        // The account must reserve room for a full `MAX_REQUESTS` vector, otherwise the runtime bound
        // above would be stricter than the space actually available and the two would disagree.
        assert!(
            ToolOracleRequestAccount::INIT_SPACE
                >= MAX_REQUESTS * CompletedRequest::INIT_SPACE
        );
    }
}
