package dev.botjaeger.rift.term

import android.os.Handler
import android.os.Looper
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.lang.ref.WeakReference
import java.util.concurrent.atomic.AtomicBoolean

/** One connection: its events are read on a thread of its own, which frees it once closed. */
private class ConnBox(val id: Int, val handle: Long) {
  val closed = AtomicBoolean(false)

  fun run(send: (Int, String) -> Unit) {
    Thread({
      while (!closed.get()) {
        val e = RiftConn.nativeNextEvent(handle, 250) ?: continue
        send(id, e)
      }
      RiftConn.nativeFree(handle)
    }, "rift-conn-events").start()
  }
}

/** A view a pane is drawn into; the view rebuilds its core, the watcher attaches the new one. */
private class Attached(val conn: Int, val pane: Long, view: RiftTermView) {
  val view = WeakReference(view)
  var epoch = 0
}

class RiftConnModule : Module() {
  private val conns = HashMap<Int, ConnBox>()
  private var nextId = 1
  private val attached = ArrayList<Attached>()
  private val main = Handler(Looper.getMainLooper())
  private var watching = false

  private fun box(id: Int): ConnBox? = synchronized(conns) { conns[id] }

  /** On the UI thread: attach every view whose core changed. */
  private fun watch() {
    attached.removeAll { it.view.get() == null }
    for (a in attached) {
      val view = a.view.get() ?: continue
      val b = box(a.conn) ?: continue
      val core = view.coreHandle.takeIf { it != 0L } ?: continue
      if (view.coreEpoch != a.epoch) {
        a.epoch = view.coreEpoch
        if (!RiftConn.nativeAttach(b.handle, a.pane, core)) a.epoch = 0
      }
    }
    if (attached.isEmpty()) {
      watching = false
    } else {
      main.postDelayed({ watch() }, 250)
    }
  }

  override fun definition() = ModuleDefinition {
    Name("RiftConn")

    Events("onConnEvent")

    Function("newIdentity") { RiftConn.nativeNewIdentity() }
    Function("parseLink") { link: String -> RiftConn.nativeParseLink(link) }

    /** 0 when the config is invalid. */
    Function("create") { config: String ->
      val h = RiftConn.nativeNew(config)
      if (h == 0L) return@Function 0
      val b = synchronized(conns) {
        val id = nextId++
        ConnBox(id, h).also { conns[id] = it }
      }
      b.run { id, json -> sendEvent("onConnEvent", mapOf("id" to id, "event" to json)) }
      b.id
    }

    Function("free") { id: Int ->
      synchronized(conns) { conns.remove(id) }?.closed?.set(true)
      Unit
    }

    Function("start") { id: Int -> box(id)?.let { RiftConn.nativeStart(it.handle) }; Unit }
    Function("stop") { id: Int -> box(id)?.let { RiftConn.nativeStop(it.handle) }; Unit }
    Function("stopAll") { RiftConn.nativeStopAll() }
    Function("suspend") { id: Int, offline: Boolean ->
      box(id)?.let { RiftConn.nativeSuspend(it.handle, offline) }; Unit
    }
    Function("restart") { id: Int, lanFirst: Boolean ->
      box(id)?.let { RiftConn.nativeRestart(it.handle, lanFirst) }; Unit
    }
    Function("reconnectNow") { id: Int -> box(id)?.let { RiftConn.nativeReconnectNow(it.handle) }; Unit }
    Function("check") { id: Int -> box(id)?.let { RiftConn.nativeCheck(it.handle) }; Unit }
    Function("giveUp") { id: Int -> box(id)?.let { RiftConn.nativeGiveUp(it.handle) }; Unit }
    Function("probe") { id: Int -> box(id)?.let { RiftConn.nativeProbe(it.handle) }; Unit }
    Function("setProbing") { id: Int, on: Boolean ->
      box(id)?.let { RiftConn.nativeSetProbing(it.handle, on) }; Unit
    }
    Function("send") { id: Int, json: String -> box(id)?.let { RiftConn.nativeSend(it.handle, json) } ?: false }
    /** A negative pane stops following. */
    Function("follow") { id: Int, pane: Double ->
      box(id)?.let { RiftConn.nativeFollow(it.handle, pane.toLong()) }; Unit
    }
    /** The pane whose full-screen program may be held tall; negative: none. */
    Function("tallOk") { id: Int, pane: Double ->
      box(id)?.let { RiftConn.nativeTallOk(it.handle, pane.toLong()) }; Unit
    }
    Function("digest") { id: Int, pane: Double ->
      box(id)?.let { RiftConn.nativeDigest(it.handle, pane.toLong().coerceAtLeast(0)) }
    }

    /** The pane's bytes go into the RiftTermView with this tag. False when no such view exists. */
    AsyncFunction("attach") { id: Int, pane: Double, viewTag: Int ->
      if (box(id) == null) return@AsyncFunction false
      val view = appContext.findView<RiftTermView>(viewTag) ?: return@AsyncFunction false
      val p = pane.toLong().coerceAtLeast(0)
      attached.removeAll { it.conn == id && it.pane == p }
      attached.add(Attached(id, p, view))
      if (!watching) {
        watching = true
        watch()
      }
      true
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("detach") { id: Int, pane: Double ->
      val p = pane.toLong().coerceAtLeast(0)
      attached.removeAll { it.conn == id && it.pane == p }
      box(id)?.let { RiftConn.nativeDetach(it.handle, p) }
      Unit
    }.runOnQueue(Queues.MAIN)

    OnDestroy {
      val all = synchronized(conns) { conns.values.toList().also { conns.clear() } }
      all.forEach { it.closed.set(true) }
    }
  }
}
