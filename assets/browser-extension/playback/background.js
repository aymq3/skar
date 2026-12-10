chrome.runtime.onMessage.addListener((message, sender) => {
  if (message?.type !== "skar-playback" || !sender.tab || sender.frameId !== 0) return;

  fetch("http://127.0.0.1:47630/playback", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-Skar-Playback": "1",
    },
    body: JSON.stringify(message.sample),
  }).catch(() => {
    // Skar may be closed. The next playback event will try again.
  });
});
