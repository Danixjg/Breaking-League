/** A request owns its result only until another request starts or it is cancelled. */
export function latestRequest() {
  let version = 0
  return {
    begin() {
      const ticket = ++version
      return () => ticket === version
    },
    cancel() { version++ },
  }
}

type ReadyEvent = { listen(cb: () => void): Promise<() => void> }

/** Both the game list and the downloaded minimap are part of reviewGames(). */
export function watchReviewIndex<T>(
  events: { gamesReady: ReadyEvent; sheetsReady: ReadyEvent },
  load: () => Promise<T>,
  show: (value: T) => void,
  report: (error: unknown) => void,
) {
  let disposed = false
  const requests = latestRequest()
  function refresh() {
    if (disposed) return
    const current = requests.begin()
    load().then(
      (value) => { if (current()) show(value) },
      (error) => { if (current()) report(error) },
    )
  }

  // Read after registration so a completion during listener setup isn't lost.
  const listeners = [events.gamesReady, events.sheetsReady].map((event) =>
    event.listen(refresh).catch((error) => {
      if (!disposed) report(error)
    }),
  )
  void Promise.all(listeners).then(refresh)
  return () => {
    disposed = true
    requests.cancel()
    for (const listener of listeners) void listener.then((stop) => stop?.())
  }
}
