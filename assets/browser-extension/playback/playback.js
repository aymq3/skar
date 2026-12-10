(() => {
  const lastSent = new WeakMap();
  const runtime = globalThis.browser?.runtime ?? chrome.runtime;
  let activePlayer;

  function report(event) {
    const player = event.target;
    if (!(player instanceof HTMLMediaElement) || player.seeking || player.ended) return;
    if (player.muted || player.volume === 0 || !Number.isFinite(player.currentTime)) return;
    if (player.paused && player !== activePlayer) return;

    const metadata = navigator.mediaSession?.metadata;
    const title = metadata?.title?.trim();
    if (!title) return;

    const now = performance.now();
    if (event.type === "timeupdate" && now - (lastSent.get(player) ?? -Infinity) < 950) return;
    lastSent.set(player, now);
    if (!player.paused) activePlayer = player;

    runtime.sendMessage({
      type: "skar-playback",
      sample: {
        title: title.slice(0, 256),
        artist: metadata.artist?.trim().slice(0, 256) ?? "",
        position: player.currentTime,
        duration: Number.isFinite(player.duration) ? player.duration : null,
        playing: !player.paused,
        rate: player.playbackRate,
      },
    }).catch(() => {});
  }

  for (const type of ["timeupdate", "playing", "pause", "seeked", "ratechange"]) {
    document.addEventListener(type, report, true);
  }
})();
