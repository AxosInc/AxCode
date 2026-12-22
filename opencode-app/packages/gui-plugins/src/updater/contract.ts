import { Schema } from "effect"
import { Ipc } from "@axcode/plugin/gui"

/**
 * Which release feed the updater reads. "stable" is the newest release; "dev" is the rolling dev
 * release tag, so a build from the dev branch installs through the same update button.
 */
export const UpdateChannel = Schema.Literals(["stable", "dev"])

/** Desktop updater preferences stored in the main process so they apply before any window opens. */
export const UpdaterPreferences = Ipc.define({
  id: "updater.preferences",
  state: Schema.Struct({
    /** Whether a downloaded update installs automatically when the app quits. */
    installOnQuit: Schema.Boolean,
    /**
     * macOS only: true when Squirrel.Mac has already staged an update for this quit, which cannot be disarmed
     * mid-session if the user later turns install-on-quit off. Always false on Windows and Linux.
     */
    pendingQuitInstall: Schema.Boolean,
    /** The feed the next check reads. Stored here so it applies before the first window opens. */
    channel: UpdateChannel,
  }),
  methods: {
    /** Turns installing downloaded updates on quit on or off, and remembers the choice. */
    setInstallOnQuit: { input: Schema.Boolean },
    /** Switches the release feed for the next check, and remembers the choice. */
    setChannel: { input: UpdateChannel },
  },
})
