import ExpoModulesCore
@_implementationOnly import RiftMobileCore

/// One connection (crates/rift-mobile/src/conn): its events are read on a
/// thread of its own and sent to JS; the handle is freed on that thread
/// once it stops reading.
private final class ConnBox {
  let id: Int
  let conn: OpaquePointer
  private let lock = NSLock()
  private var closed = false

  init(id: Int, conn: OpaquePointer) {
    self.id = id
    self.conn = conn
  }

  var isClosed: Bool {
    lock.lock()
    defer { lock.unlock() }
    return closed
  }

  func close() {
    lock.lock()
    closed = true
    lock.unlock()
  }

  /// Reads events until closed, then frees the connection.
  func run(send: @escaping (Int, String) -> Void) {
    let t = Thread { [self] in
      while !isClosed {
        guard let e = rift_conn_next_event(conn, 250) else { continue }
        let json = String(cString: e)
        rift_conn_string_free(e)
        send(id, json)
      }
      rift_conn_free(conn)
    }
    t.name = "rift-conn-events"
    t.start()
  }
}

/// A terminal view a connection's pane is drawn into. The view rebuilds its
/// core (a new size, a new surface): the watcher attaches the new one.
private struct Attached {
  let conn: Int
  let pane: UInt64
  weak var view: RiftTermView?
  var epoch = 0
}

public class RiftConnModule: Module {
  private var conns: [Int: ConnBox] = [:]
  private var nextId = 1
  private let lock = NSLock()
  private var attached: [Attached] = []
  private var watcher: Timer?

  private func box(_ id: Int) -> ConnBox? {
    lock.lock()
    defer { lock.unlock() }
    return conns[id]
  }

  /// On the main queue: attach every view whose core changed.
  private func watch() {
    attached.removeAll { $0.view == nil }
    for i in attached.indices {
      guard let view = attached[i].view, let b = box(attached[i].conn) else { continue }
      let core = view.coreHandle
      if view.coreEpoch != attached[i].epoch, let core {
        attached[i].epoch = view.coreEpoch
        rift_conn_attach(b.conn, attached[i].pane, core)
      }
    }
    if attached.isEmpty {
      watcher?.invalidate()
      watcher = nil
    }
  }

  public func definition() -> ModuleDefinition {
    Name("RiftConn")

    Events("onConnEvent")

    Function("newIdentity") { () -> String? in
      guard let s = rift_conn_new_identity() else { return nil }
      defer { rift_conn_string_free(s) }
      return String(cString: s)
    }

    Function("parseLink") { (link: String) -> String? in
      guard let s = rift_conn_parse_link(link) else { return nil }
      defer { rift_conn_string_free(s) }
      return String(cString: s)
    }

    /// 0 when the config is invalid.
    Function("create") { (config: String) -> Int in
      guard let c = rift_conn_new(config) else { return 0 }
      self.lock.lock()
      let id = self.nextId
      self.nextId += 1
      let b = ConnBox(id: id, conn: c)
      self.conns[id] = b
      self.lock.unlock()
      b.run { [weak self] id, json in
        self?.sendEvent("onConnEvent", ["id": id, "event": json])
      }
      return id
    }

    Function("free") { (id: Int) in
      self.lock.lock()
      let b = self.conns.removeValue(forKey: id)
      self.lock.unlock()
      b?.close()
    }

    /// Stops every connection in the process: the ones a reloaded JS runtime left behind
    /// (never freed) close their sockets. Called once by a new runtime before its own.
    Function("stopAll") { rift_conn_stop_all() }

    Function("start") { (id: Int) in self.box(id).map { rift_conn_start($0.conn) } }
    Function("stop") { (id: Int) in self.box(id).map { rift_conn_stop($0.conn) } }
    Function("suspend") { (id: Int, offline: Bool) in
      self.box(id).map { rift_conn_suspend($0.conn, offline) }
    }
    Function("restart") { (id: Int, lanFirst: Bool) in
      self.box(id).map { rift_conn_restart($0.conn, lanFirst) }
    }
    Function("reconnectNow") { (id: Int) in self.box(id).map { rift_conn_reconnect_now($0.conn) } }
    Function("check") { (id: Int) in self.box(id).map { rift_conn_check($0.conn) } }
    Function("giveUp") { (id: Int) in self.box(id).map { rift_conn_give_up($0.conn) } }
    Function("probe") { (id: Int) in self.box(id).map { rift_conn_probe($0.conn) } }
    Function("setProbing") { (id: Int, on: Bool) in
      self.box(id).map { rift_conn_set_probing($0.conn, on) }
    }
    Function("send") { (id: Int, json: String) -> Bool in
      self.box(id).map { rift_conn_send($0.conn, json) } ?? false
    }
    /// A negative pane stops following.
    Function("follow") { (id: Int, pane: Double) in
      self.box(id).map { rift_conn_follow($0.conn, Int64(pane)) }
    }
    /// The pane whose full-screen program may be held tall; negative: none.
    Function("tallOk") { (id: Int, pane: Double) in
      self.box(id).map { rift_conn_tall_ok($0.conn, Int64(pane)) }
    }
    Function("digest") { (id: Int, pane: Double) -> String? in
      guard let b = self.box(id), let s = rift_conn_digest(b.conn, UInt64(max(0, pane))) else {
        return nil
      }
      defer { rift_conn_string_free(s) }
      return String(cString: s)
    }

    /// The pane's bytes go into the RiftTermView with this tag. False when
    /// no such view exists.
    AsyncFunction("attach") { (id: Int, pane: Double, viewTag: Int) -> Bool in
      guard self.box(id) != nil,
        let view = self.appContext?.findView(withTag: viewTag, ofType: RiftTermView.self)
      else { return false }
      let p = UInt64(max(0, pane))
      self.attached.removeAll { $0.conn == id && $0.pane == p }
      self.attached.append(Attached(conn: id, pane: p, view: view))
      self.watch()
      if self.watcher == nil {
        self.watcher = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
          self?.watch()
        }
      }
      return true
    }.runOnQueue(.main)

    AsyncFunction("detach") { (id: Int, pane: Double) in
      let p = UInt64(max(0, pane))
      self.attached.removeAll { $0.conn == id && $0.pane == p }
      self.box(id).map { rift_conn_detach($0.conn, p) }
    }.runOnQueue(.main)

    OnDestroy {
      self.watcher?.invalidate()
      self.lock.lock()
      let all = self.conns.values
      self.conns.removeAll()
      self.lock.unlock()
      all.forEach { $0.close() }
    }
  }
}
