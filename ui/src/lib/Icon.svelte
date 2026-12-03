<!--
  The one icon component. `name` is the Data Dragon champion id ("MonkeyKing") or the
  item id ("3078"). Champions are circles with a team-coloured 2 px ring, items squares
  with a 1 px gold frame. Bans render in greyscale (never struck through). Missing
  icons show initials in the same frame, never a broken image.
-->
<script lang="ts">
  import { ariaLabel, frameWidth, iconStyle, resolveIcon, useSquare, type IconKind } from './icon'
  import { iconStore, type IconStore } from './iconStore.svelte'

  interface Props {
    kind: IconKind
    name: string
    size?: number
    side?: 'Blue' | 'Red' | null
    banned?: boolean
    /** Injected in tests; defaults to the app-wide store. */
    store?: IconStore
  }

  let { kind, name, size = 48, side = null, banned = false, store = iconStore() }: Props = $props()

  $effect(() => {
    void store.load()
  })
  $effect(() => {
    if (useSquare(kind, size)) void store.square(name)
  })

  const icon = $derived(resolveIcon(store.lookup, kind, name, size))
  const border = $derived(frameWidth(kind))

  function squareFailed() {
    delete store.lookup.squares[name]
  }
</script>

<span
  class="icon {kind}"
  class:banned
  class:blue={side === 'Blue'}
  class:red={side === 'Red'}
  role="img"
  aria-label={ariaLabel(icon.label, banned)}
  title={icon.label}
  style="width: {size}px; height: {size}px; border-width: {border}px"
>
  {#if icon.mode === 'sprite'}
    <span class="inner" style={iconStyle(icon.sprite, icon.sheet, size, border)}></span>
  {:else if icon.mode === 'square'}
    <img class="inner" src={icon.url} alt="" width={size - 2 * border} height={size - 2 * border} onerror={squareFailed} />
  {:else}
    <span class="inner initials" style="font-size: {Math.max(8, Math.round(size * 0.36))}px">{icon.text}</span>
  {/if}
</span>

<style>
  .icon {
    display: inline-flex;
    box-sizing: border-box;
    flex: none;
    overflow: hidden;
    border-style: solid;
    border-color: var(--frame-strong);
    background: var(--panel);
    vertical-align: middle;
  }
  .champion {
    border-radius: 50%;
  }
  .champion.blue {
    border-color: var(--blue-side);
  }
  .champion.red {
    border-color: var(--red-side);
  }
  .item {
    border-color: var(--gold);
  }
  .inner {
    display: block;
    width: 100%;
    height: 100%;
    background-repeat: no-repeat;
  }
  img.inner {
    object-fit: cover;
  }
  .champion .inner {
    border-radius: 50%;
  }
  .initials {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    font-family: var(--heading-font, Cinzel, serif);
    letter-spacing: 0.02em;
    user-select: none;
  }
  .banned .inner {
    filter: grayscale(1) brightness(0.7);
  }
</style>
