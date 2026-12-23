export type ViktorModel = {
  readonly id: string
  readonly name: string
  readonly context: number
  readonly prompt: number
  readonly completion: number
}

const model = (id: string, name: string, prompt: number, completion: number, context = 200_000): ViktorModel => ({
  id,
  name,
  context,
  prompt,
  completion,
})

// Option ids mirrored from viktor.com /api/coworker/model-settings. Values are approximate USD per million tokens.
export const VIKTOR_MODELS: readonly ViktorModel[] = [
  model("ultra", "Ultra (Claude Opus 5.6)", 5, 25),
  model("smart", "Smart (Claude Opus 5.6)", 4, 20),
  model("balanced", "Balanced (GPT-6.1 Sol)", 1.25, 10),
  model("cheap", "Cheap (Claude Haiku 5.5)", 0.1, 0.5),
  model("smart-writing", "Smart Writing (Claude Opus 5.5)", 3, 15),
  model("balanced-writing", "Balanced Writing (Claude Sonnet 5.5)", 1.5, 7.5),
  model("claude-opus-5-6", "Claude Opus 5.6", 5, 25),
  model("claude-opus-5-5", "Claude Opus 5.5", 4, 20),
  model("claude-opus-5", "Claude Opus 5", 4, 20),
  model("claude-opus-4-8", "Claude Opus 4.8", 4, 20),
  model("claude-opus-4-7", "Claude Opus 4.7", 4, 20),
  model("claude-opus-4-6", "Claude Opus 4.6", 4, 20),
  model("claude-sonnet-5-6", "Claude Sonnet 5.6", 2, 10),
  model("claude-sonnet-5-5", "Claude Sonnet 5.5", 2, 10),
  model("claude-sonnet-5", "Claude Sonnet 5", 2, 10),
  model("claude-sonnet-4-6", "Claude Sonnet 4.6", 2, 10),
  model("claude-fable-5-2", "Claude Fable 5.2", 4, 20),
  model("claude-fable-5-1", "Claude Fable 5.1", 4, 20),
  model("claude-fable-5", "Claude Fable 5", 4, 20),
  model("gpt-6.3-astra", "GPT-6.3 Astra", 4, 20),
  model("gpt-6.2-astra", "GPT-6.2 Astra", 4, 20),
  model("gpt-6-astra", "GPT-6 Astra", 4, 20),
  model("gpt-6.2-sol", "GPT-6.2 Sol", 1.5, 10),
  model("gpt-6.1-sol", "GPT-6.1 Sol", 1.25, 10),
  model("gpt-6-sol", "GPT-6 Sol", 1.25, 10),
  model("gpt-6.1-terra", "GPT-6.1 Terra", 0.5, 5),
  model("gpt-5.6-sol", "GPT-5.6 Sol", 1, 8),
  model("gpt-5.6-terra", "GPT-5.6 Terra", 0.4, 4),
  model("gpt-6-luna", "GPT-6 Luna", 0.1, 0.5),
  model("gpt-5.6-luna", "GPT-5.6 Luna", 0.1, 0.5),
  model("gpt-5.5", "GPT-5.5", 0.8, 6),
  model("gpt-5.4", "GPT-5.4", 0.8, 6),
  model("deepseek-v4.1-flash-1214", "DeepSeek V4.1 Flash (1214)", 0.15, 0.6),
  model("deepseek-v4.1-flash-1017", "DeepSeek V4.1 Flash (1017)", 0.15, 0.6),
  model("deepseek-ai/DeepSeek-V4-Pro-0813", "DeepSeek V4 Pro (0813)", 0.6, 2),
  model("gemini-4-hydrogen", "Gemini 4 Hydrogen", 1.25, 7.5),
  model("gemini-4-neon", "Gemini 4 Neon", 1.25, 7.5),
  model("gemini-3-flash-preview", "Gemini Flash 3", 0.2, 1.2),
  model("grok-4.7", "Grok 4.7", 2, 6),
  model("zai-org/GLM-5.3", "GLM 5.3", 0.5, 2),
  model("kimi-k3", "Kimi K3", 0.6, 2.5),
  model("@cf/moonshotai/kimi-k2.6", "Kimi K2.6", 0.3, 1.2),
]

export const DEFAULT_MODEL = "smart"

export const modelById = (id: string) => VIKTOR_MODELS.find((item) => item.id === id)
