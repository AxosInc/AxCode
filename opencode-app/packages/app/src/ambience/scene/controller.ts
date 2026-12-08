import { createRoot, createSignal } from "solid-js"
import { createMemo, type Accessor } from "solid-js"
import { useSettings } from "@/settings/model"
import { EMPTY_SCENE, normalize, type SceneDoc } from "./layers"
import { loadScene, saveScene } from "../persist"

/**
 * Whether the decorative props take the pointer. It is a page-level switch, not a stored preference: the scene is
 * edited while the Ambience page is open and the flag goes away with the session.
 */
export const [sceneEditing, setSceneEditing] = createRoot(() => createSignal(false))

export interface SceneController {
  scene: Accessor<SceneDoc>
  /** Replaces the scene, normalises it, and writes it through whichever persistence tier fits. */
  commit: (next: SceneDoc) => void
  reset: () => void
}

/**
 * One owner for the scene document: it loads from the settings record (or the spill key), and every write goes back
 * through `saveScene`, so an oversized layout moves to the spill and the settings record is cleared instead of
 * carrying a second, older copy.
 */
export function createSceneController(): SceneController {
  const settings = useSettings()
  const stored = createMemo(() => settings.ambience.scene())
  const [scene, setScene] = createSignal<SceneDoc>(loadScene(stored()))

  // A scene imported or cleared elsewhere (another window, a reset) has to replace the one in view.
  let seen = stored()

  const current = createMemo(() => {
    const value = stored()

    if (value !== seen) {
      seen = value
      setScene(loadScene(value))
    }

    return scene()
  })

  const commit = (next: SceneDoc) => {
    const normalized = normalize(next)
    setScene(normalized)
    const saved = saveScene(normalized)
    settings.ambience.setScene(saved)
    seen = saved
  }

  return { scene: current, commit, reset: () => commit(EMPTY_SCENE) }
}
