package dev.botjaeger.rift.term

/**
 * The connection to the desktop (crates/rift-mobile/src/android_conn.rs). A
 * handle of 0 does nothing. Events are JSON strings read with nativeNextEvent.
 */
object RiftConn {
  init {
    System.loadLibrary("rift_mobile")
  }

  @JvmStatic external fun nativeNew(config: String): Long
  @JvmStatic external fun nativeFree(handle: Long)
  @JvmStatic external fun nativeStart(handle: Long)
  @JvmStatic external fun nativeStop(handle: Long)
  @JvmStatic external fun nativeSuspend(handle: Long, offline: Boolean)
  @JvmStatic external fun nativeRestart(handle: Long, lanFirst: Boolean)
  @JvmStatic external fun nativeReconnectNow(handle: Long)
  @JvmStatic external fun nativeCheck(handle: Long)
  @JvmStatic external fun nativeGiveUp(handle: Long)
  @JvmStatic external fun nativeProbe(handle: Long)
  @JvmStatic external fun nativeSetProbing(handle: Long, on: Boolean)
  @JvmStatic external fun nativeSend(handle: Long, json: String): Boolean
  /** A negative pane stops following. */
  @JvmStatic external fun nativeFollow(handle: Long, pane: Long)
  /** The pane whose full-screen program may be held tall; negative: none. */
  @JvmStatic external fun nativeTallOk(handle: Long, pane: Long)
  /** `view` is a RiftCore.nativeNew handle; on the UI thread. */
  @JvmStatic external fun nativeAttach(handle: Long, pane: Long, view: Long): Boolean
  @JvmStatic external fun nativeDetach(handle: Long, pane: Long)
  @JvmStatic external fun nativeNextEvent(handle: Long, timeoutMs: Long): String?
  @JvmStatic external fun nativeDigest(handle: Long, pane: Long): String?
  @JvmStatic external fun nativeNewIdentity(): String?
  @JvmStatic external fun nativeParseLink(link: String): String?
  @JvmStatic external fun nativeStopAll()
}
