// Added by Skar (Settings > Tabs > Agent connections). Tells Skar, on this computer only, when a
// session starts, finishes or needs you. Delete this file or click Disconnect to stop.
const PORT = process.env.SKAR_AGENT_PORT || 47630
const STATUS = {
  "session.execution.started": ["running", "Working…"],
  "session.execution.succeeded": ["finished", "Finished"],
  "session.execution.interrupted": ["finished", "Stopped"],
  "session.execution.failed": ["needs_attention", "Stopped by an error"],
  "permission.asked": ["needs_attention", "Waiting for approval"],
  "permission.replied": ["running", "Working…"],
  "form.created": ["needs_attention", "Waiting for your input"],
  "form.replied": ["running", "Working…"],
  "form.cancelled": ["running", "Working…"],
  "session.deleted": ["ended", ""],
}

export default {
  id: "skar",
  setup(ctx) {
    const stop = new AbortController()
    const here = ctx.location.directory

    async function report(event) {
      const [status, detail] = STATUS[event.type]
      let id = event.data.sessionID ?? event.data.form?.sessionID
      let session = {}
      if (status !== "ended") {
        session = await ctx.session.get({ sessionID: id })
        // OpenCode loads this once per folder, and every copy sees every session.
        if (session.location?.directory !== here) return
        if (session.parentID) {
          // A subagent finishing isn't news, but its questions are.
          if (event.type.startsWith("session.")) return
          id = session.parentID
          session = await ctx.session.get({ sessionID: id })
        }
      }
      await fetch(`http://127.0.0.1:${PORT}/agent-event`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        signal: AbortSignal.timeout(500),
        body: JSON.stringify({
          harness: "opencode",
          session_id: id,
          cwd: here,
          title: session.title?.slice(0, 200),
          status,
          detail,
          managed: true,
        }),
      })
    }

    void (async () => {
      try {
        const types = Object.keys(STATUS)
        for await (const event of ctx.event.subscribe({ types, signal: stop.signal })) {
          // Skar may be closed. One at a time, so reports arrive in order.
          await report(event).catch(() => {})
        }
      } catch {}
    })()
    return () => stop.abort()
  },
}
