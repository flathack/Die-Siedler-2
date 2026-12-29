// Deterministischer Lockstep-Multiplayer-Adapter fuer den Browser (Issue #49).
// Bindet `WasmLockstep` ueber BroadcastChannel (Multi-Tab im selben Browser ohne Server)
// oder optionales WebSocket-Relay mit Turn-Sync, State-Hash-Desync-Pruefung und Lobby-Chat.

export class LockstepNetworkAdapter {
  constructor(wasmLockstepClass, onStatus, onChat) {
    this.WasmLockstep = wasmLockstepClass;
    this.onStatus = onStatus || (() => {});
    this.onChat = onChat || (() => {});
    this.session = null;
    this.channel = null;
    this.ws = null;
    this.roomId = null;
    this.localPlayer = 0;
    this.peers = new Set();
    this.desynced = false;
  }

  connectRoom(roomId, localPlayer, playerCount = 2, turnLength = 5, wsUrl = "") {
    this.disconnect();
    this.roomId = roomId || "siedler2-hd-raum";
    this.localPlayer = Number(localPlayer) || 0;
    this.desynced = false;
    this.peers = new Set([this.localPlayer]);
    const participants = Array.from({ length: playerCount }, (_, i) => i);
    this.session = new this.WasmLockstep(JSON.stringify(participants), turnLength);

    if (wsUrl && /^wss?:\/\//.test(wsUrl)) {
      try {
        this.ws = new WebSocket(wsUrl);
        this.ws.addEventListener("open", () => {
          this.sendRaw({ kind: "join", room: this.roomId, player: this.localPlayer });
          this.onStatus(`WebSocket verbunden: Raum '${this.roomId}' als Spieler ${this.localPlayer + 1}`);
        });
        this.ws.addEventListener("message", (ev) => this.handleIncoming(JSON.parse(ev.data)));
        this.ws.addEventListener("error", () =>
          this.onStatus("WebSocket-Fehler — nutze lokalen BroadcastChannel.")
        );
      } catch {
        this.onStatus("WebSocket nicht erreichbar — nutze BroadcastChannel.");
      }
    }

    if (typeof BroadcastChannel !== "undefined") {
      this.channel = new BroadcastChannel(`s2_lockstep_${this.roomId}`);
      this.channel.onmessage = (ev) => this.handleIncoming(ev.data);
      this.sendRaw({ kind: "join", room: this.roomId, player: this.localPlayer });
    }

    this.onStatus(
      `Lockstep bereit · Raum '${this.roomId}' · Spieler ${this.localPlayer + 1}/${playerCount} · Turn ${turnLength} Ticks`
    );
  }

  disconnect() {
    if (this.channel) {
      this.channel.close();
      this.channel = null;
    }
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    if (this.session) {
      this.session.free();
      this.session = null;
    }
    this.roomId = null;
  }

  sendRaw(msg) {
    if (this.channel) {
      this.channel.postMessage(msg);
    }
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify(msg));
    }
  }

  sendChat(text) {
    const clean = String(text || "").trim();
    if (!clean) return;
    const msg = { kind: "chat", player: this.localPlayer, text: clean };
    this.sendRaw(msg);
    this.onChat(`Spieler ${this.localPlayer + 1}: ${clean}`);
  }

  handleIncoming(msg) {
    if (!msg) return;
    if (msg.kind === "join") {
      this.peers.add(msg.player);
      this.onStatus(
        `Raum '${this.roomId}': ${this.peers.size} Teilnehmer verbunden (Spieler ${Array.from(this.peers)
          .map((p) => p + 1)
          .join(", ")})`
      );
    } else if (msg.kind === "chat") {
      this.onChat(`Spieler ${msg.player + 1}: ${msg.text}`);
    } else if (msg.kind === "turn_packet" && this.session) {
      try {
        this.session.submit_packet_json(msg.packetJson);
      } catch (e) {
        this.onStatus(`Paketfehler: ${e}`);
      }
    }
  }

  /**
   * Prueft deterministischen Lockstep-Sync & Desync-Erkennung mit echten WASM-Peers auf zwei frischen Instanzen.
   */
  runSelfLoopbackCheck(wasmGameClass) {
    if (!this.WasmLockstep || !wasmGameClass) return { ok: false, reason: "Engine nicht geladen" };
    const gA = wasmGameClass.new_two_player(4242n, 640, 480, 1);
    const gB = wasmGameClass.new_two_player(4242n, 640, 480, 1);
    const sA = new this.WasmLockstep("[0,1]", 5);
    const sB = new this.WasmLockstep("[0,1]", 5);

    const initHash = gA.state_hash_hex();
    const raw0 = JSON.stringify({ turn_index: 0, player: 0, commands: [], state_hash_hex: initHash });
    const raw1 = JSON.stringify({ turn_index: 0, player: 1, commands: [], state_hash_hex: initHash });
    sA.submit_packet_json(raw0);
    sA.submit_packet_json(raw1);
    sB.submit_packet_json(raw0);
    sB.submit_packet_json(raw1);

    const advA = sA.try_advance_turn(gA);
    const advB = sB.try_advance_turn(gB);
    const hashA = gA.state_hash_hex();
    const hashB = gB.state_hash_hex();

    // Desync-Erkennung fuer Turn 1 pruefen (unterschiedliche state_hash_hex!)
    let desyncDetected = false;
    sA.submit_packet_json(JSON.stringify({ turn_index: 1, player: 0, commands: [], state_hash_hex: hashA }));
    sA.submit_packet_json(JSON.stringify({ turn_index: 1, player: 1, commands: [], state_hash_hex: "deadbeef00000000" }));
    try {
      sA.try_advance_turn(gA);
    } catch {
      desyncDetected = true;
    }

    const turnAfter = Number(sB.current_turn());
    sA.free();
    sB.free();
    gA.free();
    gB.free();

    const ok = advA && advB && hashA === hashB && desyncDetected && turnAfter === 1;
    return { ok, hash: hashA, desyncDetected, turnAfter };
  }
}
