// Visible Codex choices from openai/codex, codex-rs/models-manager/models.json
// (2026-12-12). Request support and fingerprint coverage evolve independently.
const codexModels = [
  'gpt-6.3-astra', 'gpt-6.2-sol', 'gpt-6.2-astra', 'gpt-6-astra',
  'gpt-6.1-sol', 'gpt-6.1-terra', 'gpt-6-sol', 'gpt-6-luna',
  'gpt-5.6-sol', 'gpt-5.6-terra', 'gpt-5.6-luna', 'gpt-5.5',
]

export function requestModels(baselineModels: readonly string[]): string[] {
  return [...new Set([...codexModels, ...baselineModels])]
}
