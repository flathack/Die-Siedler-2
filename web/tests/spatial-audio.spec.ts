import { expect, test } from "@playwright/test";

test.describe("Issue #71: Spatial Camera/Zoom WebAudio Foley, Synth Music & XMIDI Playback", () => {
  test("pans work sounds left/right by camera position, attenuates with zoom & distance, and decodes IFF XMIDI tracks", async ({
    page,
  }) => {
    await page.goto("/");
    await page.waitForFunction(() => Boolean(window.__S2_DEBUG__?.ready), undefined, {
      timeout: 20_000,
    });

    await expect(page.getByTestId("btn-audio")).toHaveText("Audio: Aus");
    await page.getByTestId("btn-audio").click();
    await expect(page.getByTestId("btn-audio")).toHaveText("Audio: Ein");

    const audioChecks = await page.evaluate(() => {
      const api = window.__S2_DEBUG__!;
      // HQ 0 is centered around (21, 32). Node (17, 32) is to the West (left speaker),
      // Node (25, 32) is to the East (right speaker), and Node (60, 60) is far offscreen!
      const leftAxe = api.triggerSoundAtNode("axe", 17, 32);
      const rightAnvil = api.triggerSoundAtNode("anvil", 25, 32);
      const farBirds = api.triggerSoundAtNode("birds", 60, 60);

      const closeCenter = api.triggerSoundAtNode("hammer", 21, 32);
      api.zoomAtCursor(640, 360, 0.45);
      const zoomedOutCenter = api.triggerSoundAtNode("hammer", 21, 32);
      api.zoomAtCursor(640, 360, 1 / 0.45);

      // Construct a clean-room minimal IFF XMID track (`FORM .... XMID EVNT ....`) with 2 notes + EOT
      const evnt = new Uint8Array([
        0x04, // delay 4 ticks
        0x90, 62, 100, 18, // NoteOn ch0 D4 vel=100 dur=18
        0x12, // delay 18 ticks
        0x90, 69, 96, 24, // NoteOn ch0 A4 vel=96 dur=24
        0xff, 0x2f, 0x00, // End of Track
      ]);
      const pad = evnt.length & 1;
      const formLen = 4 + 8 + evnt.length + pad;
      const xmid = new Uint8Array(8 + formLen);
      const dv = new DataView(xmid.buffer);
      xmid.set([0x46, 0x4f, 0x52, 0x4d], 0); // "FORM"
      dv.setUint32(4, formLen, false);
      xmid.set([0x58, 0x4d, 0x49, 0x44], 8); // "XMID"
      xmid.set([0x45, 0x56, 0x4e, 0x54], 12); // "EVNT"
      dv.setUint32(16, evnt.length, false);
      xmid.set(evnt, 20);

      const xmidiOk = api.importXmidiBytes(xmid);
      const telemetry = api.audioTelemetry();

      return {
        leftAxe,
        rightAnvil,
        farBirds,
        closeGain: closeCenter.gain,
        zoomedOutGain: zoomedOutCenter.gain,
        xmidiOk,
        telemetry,
      };
    });

    expect(audioChecks.leftAxe.triggered).toBe(true);
    expect(audioChecks.leftAxe.pan).toBeLessThan(-0.15);
    expect(audioChecks.rightAnvil.triggered).toBe(true);
    expect(audioChecks.rightAnvil.pan).toBeGreaterThan(0.15);
    expect(audioChecks.farBirds.triggered).toBe(false);
    expect(audioChecks.farBirds.gain).toBe(0);
    expect(audioChecks.closeGain).toBeGreaterThan(audioChecks.zoomedOutGain);
    expect(audioChecks.xmidiOk).toBe(true);
    expect(audioChecks.telemetry.enabled).toBe(true);
    expect(audioChecks.telemetry.xmidiLoaded).toBe(1);
    expect(audioChecks.telemetry.playedEventsCount).toBeGreaterThanOrEqual(4);
  });
});
