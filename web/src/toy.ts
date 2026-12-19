const sides = ['top', 'right', 'bottom', 'left'] as const
type ContainerState = { safeArea: Record<(typeof sides)[number], number> }

declare global {
  interface Window {
    toy?: {
      isSupport(ability: string): Promise<boolean>
      getContainerState(): Promise<ContainerState>
      onContainerChange(listener: (state: ContainerState) => void): () => void
    }
  }
}

export function bindToySafeArea(host: HTMLElement) {
  host.classList.add('toy')
  const script = document.getElementById('toy-sdk')
  const params = new URLSearchParams(location.search)
  // The publisher's mobile iframe runs the Web SDK. Its capsule overlays y=55..87,
  // while the bottom bar is already outside the iframe. Apply before first paint.
  if (params.get('preview') === '1' && params.get('mobile') === '1') {
    host.style.setProperty('--safe-top', '87px')
  }

  let disposed = false
  let revision = 0
  let unsubscribe: (() => void) | undefined

  function apply({ safeArea }: ContainerState) {
    if (disposed || !sides.every((side) => Number.isFinite(safeArea?.[side]) && safeArea[side] >= 0)) return
    revision++
    // Toy supplies CSS pixels, including the capsule. Zero is an explicit inset too.
    for (const side of sides) host.style.setProperty('--safe-' + side, safeArea[side] + 'px')
  }

  async function connect() {
    const toy = window.toy
    if (!toy?.isSupport) return
    const supports = async (name: string) => {
      try {
        return await toy.isSupport(name)
      } catch {
        return false
      }
    }
    const [canRead, canWatch] = await Promise.all([supports('getContainerState'), supports('onContainerChange')])
    if (disposed) return

    const refresh = async () => {
      const request = ++revision
      try {
        const state = await toy.getContainerState()
        // A notification can arrive while the initial snapshot is in flight.
        if (request === revision) apply(state)
      } catch {
        // Keep the browser insets or the last good snapshot.
      }
    }

    if (canRead) void refresh()
    if (canWatch) {
      try {
        unsubscribe = toy.onContainerChange(apply)
      } catch {
        // Older hosts may expose the listener without supporting it.
      }
    }
    if (canRead && !unsubscribe) {
      window.addEventListener('resize', refresh)
      unsubscribe = () => window.removeEventListener('resize', refresh)
    }
  }

  if (window.toy) void connect()
  else script?.addEventListener('load', connect, { once: true })

  return () => {
    disposed = true
    script?.removeEventListener('load', connect)
    unsubscribe?.()
    host.classList.remove('toy')
    for (const side of sides) host.style.removeProperty('--safe-' + side)
  }
}
