export type SumusModel = {
  readonly id: string
  readonly name: string
  readonly context: number
  readonly prompt: number
  readonly completion: number
  readonly cacheRead: number
  readonly cacheWrite: number
}

// Catalog mirrored from sumus.ai /api/app/billing/model-prices. Prices are USD per token on Sumus' side;
// the provider reports USD per million tokens like every other AxCode provider.
export const SUMUS_MODELS: readonly SumusModel[] = [
  { id: "anthropic/claude-opus-5.6", name: "Claude Opus 5.6", context: 200_000, prompt: 0.000004, completion: 0.00002, cacheRead: 2e-7, cacheWrite: 0.000005 },
  { id: "anthropic/claude-sonnet-5.6", name: "Claude Sonnet 5.6", context: 200_000, prompt: 0.000002, completion: 0.00001, cacheRead: 1e-7, cacheWrite: 0.0000025 },
  { id: "anthropic/claude-opus-5.5", name: "Claude Opus 5.5", context: 200_000, prompt: 0.000004, completion: 0.00002, cacheRead: 2e-7, cacheWrite: 0.000005 },
  { id: "anthropic/claude-sonnet-5.5", name: "Claude Sonnet 5.5", context: 200_000, prompt: 0.000002, completion: 0.00001, cacheRead: 1e-7, cacheWrite: 0.0000025 },
  { id: "anthropic/claude-fable-5.2", name: "Claude Fable 5.2", context: 200_000, prompt: 0.000008, completion: 0.00004, cacheRead: 2e-7, cacheWrite: 0.00001 },
  { id: "anthropic/claude-haiku-5.5", name: "Claude Haiku 5.5", context: 200_000, prompt: 1e-7, completion: 5e-7, cacheRead: 1e-8, cacheWrite: 1.25e-7 },
  { id: "x-ai/grok-4.7", name: "Grok 4.7", context: 200_000, prompt: 0.000002, completion: 0.000006, cacheRead: 5e-7, cacheWrite: 0.000002 },
  { id: "openai/gpt-6.3-astra", name: "GPT-6.3 Astra", context: 200_000, prompt: 0.000008, completion: 0.00004, cacheRead: 4e-7, cacheWrite: 0.00001 },
  { id: "openai/gpt-6.2-sol", name: "GPT-6.2 Sol", context: 200_000, prompt: 0.000002, completion: 0.00001, cacheRead: 1e-7, cacheWrite: 0.0000025 },
  { id: "openai/gpt-6.1-terra", name: "GPT-6.1 Terra", context: 200_000, prompt: 0.000001, completion: 0.000005, cacheRead: 5e-8, cacheWrite: 0.00000125 },
  { id: "openai/gpt-6-luna", name: "GPT-6 Luna", context: 200_000, prompt: 1e-7, completion: 5e-7, cacheRead: 1e-8, cacheWrite: 1.25e-7 },
  { id: "google/gemini-4-carbon", name: "Gemini 4 Carbon", context: 200_000, prompt: 0.000004, completion: 0.00002, cacheRead: 2e-7, cacheWrite: 0.000004 },
  { id: "google/gemini-4-neon", name: "Gemini 4 Neon", context: 200_000, prompt: 0.000003, completion: 0.000015, cacheRead: 1.5e-7, cacheWrite: 0.000003 },
  { id: "google/gemini-helium", name: "Gemini Helium", context: 200_000, prompt: 0.0000015, completion: 0.0000075, cacheRead: 7.5e-8, cacheWrite: 0.0000015 },
  { id: "google/gemini-4-hydrogen", name: "Gemini 4 Hydrogen", context: 200_000, prompt: 0.0000015, completion: 0.0000075, cacheRead: 7.5e-8, cacheWrite: 0.0000015 },
  { id: "deepseek/deepseek-v4.1-flash-1214", name: "DeepSeek V4.1 Flash 1214", context: 128_000, prompt: 1.5e-7, completion: 6e-7, cacheRead: 3e-9, cacheWrite: 1.5e-7 },
  { id: "deepseek/deepseek-v4-pro-0813", name: "DeepSeek V4.1 Pro 0813", context: 128_000, prompt: 6.6e-7, completion: 1.98e-6, cacheRead: 2.2e-8, cacheWrite: 6.6e-7 },
  { id: "z-ai/glm-5.4", name: "GLM 5.4", context: 128_000, prompt: 0.0000014, completion: 0.0000044, cacheRead: 2.6e-7, cacheWrite: 0.0000014 },
  { id: "minimax/minimax-m4", name: "MiniMax M4", context: 200_000, prompt: 0.0000008, completion: 0.0000031, cacheRead: 5e-8, cacheWrite: 8e-7 },
]

export const DEFAULT_MODEL = "anthropic/claude-opus-5.6"

export const modelById = (id: string) => SUMUS_MODELS.find((model) => model.id === id)
