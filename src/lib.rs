use anchor_lang::prelude::*;

pub const MAX_REQUESTS: usize = 50;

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
    Direct(#[max_len(100)] String),
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Eq, PartialEq, InitSpace)]
#[repr(u8)]
pub enum ToolOracleRequestInput {
    /// An external account whose data will be used as the prompt source. Useful for larger queries
    Account(Pubkey),
    /// In-line storage for small prompts
    Direct(#[max_len(100)] String),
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
    // Must be >1 and < MAX_REQUESTS
    pub max_requests: u8,
    // A regex to apply to the final output before writing to the
    // output account.
    #[max_len(100)]
    pub output_filter: Option<String>,
}
