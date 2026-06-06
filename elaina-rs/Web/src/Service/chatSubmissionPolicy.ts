export interface ChatSubmissionPolicy {
  inputEditable: boolean;
  submitEnabled: boolean;
}

export const resolveChatSubmissionPolicy = (
  submissionLocked: boolean,
): ChatSubmissionPolicy => ({
  inputEditable: true,
  submitEnabled: !submissionLocked,
});
