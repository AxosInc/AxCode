/**
 * Where the scene lives between restarts.
 *
 * The layout document is small and goes in the settings store, which already syncs across windows. A layout that grows
 * past `MAX_INLINE` spills to its own versioned key instead, so an oversized scene can never corrupt the settings
 * record. Media bytes never go either place: a GIF or a video layer keeps a `layer://<id>` reference and the file
 * lives in IndexedDB, the same tier `shell/infinite-look.ts` uses for its background video.
 */

import { EMPTY_SCENE, exportScene, importScene, type SceneDoc } from "./scene/layers"

/** Versioned so a future document shape can migrate instead of overwriting the old one. */
export const SCENE_KEY = "axcode.ambience.scene.v1"

/** Past this many characters the document is not worth putting in the settings record. */
export const MAX_INLINE = 120_000

const DB_NAME = "axcode-ambience"

const STORE = "media"

/** The stored layout: the settings copy when it has one, else the spill, else an empty scene. */
export function loadScene(inline: string | undefined): SceneDoc {
  const fromSettings = inline ? importScene(inline) : undefined

  if (fromSettings) return fromSettings

  const spilled = read(SCENE_KEY)

  if (!spilled) return EMPTY_SCENE

  return importScene(spilled) ?? EMPTY_SCENE
}

/**
 * Saves the layout and returns what the settings record should carry. `undefined` means the document went to the
 * spill key, so the caller clears the inline copy instead of writing a second, older one.
 */
export function saveScene(scene: SceneDoc): string | undefined {
  const text = exportScene(scene)

  if (text.length > MAX_INLINE) {
    write(SCENE_KEY, text)

    return undefined
  }

  // A later scene that fits again supersedes the spilled one, so it is removed rather than left to come back.
  remove(SCENE_KEY)

  return text
}

/** Media bytes for one layer, by its stable id. */
export function putMedia(id: string, blob: Blob) {
  return store((media) => media.put(blob, id), "readwrite")
}

export async function getMedia(id: string) {
  const value = await store((media) => media.get(id), "readonly").catch(() => undefined)

  // SAFETY: `putMedia` is the only writer of this object store and it stores a Blob under the layer id.
  return value as Blob | undefined
}

export function removeMedia(id: string) {
  return store((media) => media.delete(id), "readwrite").catch(() => undefined)
}

/** The reference a layer stores for bytes held in IndexedDB. */
export function mediaRef(id: string) {
  return `layer://${id}`
}

export function mediaID(source: string | undefined) {
  return source?.startsWith("layer://") ? source.slice("layer://".length) : undefined
}

function store(run: (media: IDBObjectStore) => IDBRequest, mode: IDBTransactionMode) {
  return new Promise<unknown>((resolve, reject) => {
    if (typeof indexedDB === "undefined") {
      reject(new Error("no indexeddb"))

      return
    }

    const open = indexedDB.open(DB_NAME, 1)
    open.onupgradeneeded = () => open.result.createObjectStore(STORE)
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const request = run(open.result.transaction(STORE, mode).objectStore(STORE))
      request.onsuccess = () => resolve(request.result)
      request.onerror = () => reject(request.error)
    }
  })
}

// Storage throws in private windows and when the quota is gone; a missing scene is better than a crash.
function read(key: string) {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value)
  } catch {}
}

function remove(key: string) {
  try {
    localStorage.removeItem(key)
  } catch {}
}
