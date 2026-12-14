<script lang="ts">
  import { api, avatarColor, errorText, formatFullDate, formatListDate, type ChatMessage, type ChatSpace } from "./api";
  import { chatHtml } from "./chatText";
  import ErrorBanner from "./ErrorBanner.svelte";
  import Icon from "./Icon.svelte";

  let { email }: { email: string } = $props();

  let spaces = $state<ChatSpace[]>([]);
  let selected = $state<ChatSpace | null>(null);
  let messages = $state<ChatMessage[]>([]);
  let nextToken = $state<string | undefined>(undefined);
  let loadingSpaces = $state(true);
  let loadingMessages = $state(false);
  let error = $state("");
  let scroller = $state<HTMLElement>();

  $effect(() => {
    // Re-run only when the account changes (the parent also re-creates this view per account).
    void email;
    loadSpaces();
  });

  async function loadSpaces() {
    loadingSpaces = true;
    try {
      spaces = await api.chatSpaces(email);
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      loadingSpaces = false;
    }
  }

  async function select(space: ChatSpace) {
    selected = space;
    messages = [];
    nextToken = undefined;
    await load(space, undefined);
    if (selected?.name === space.name) scroller?.scrollTo({ top: scroller.scrollHeight });
  }

  async function load(space: ChatSpace, token: string | undefined) {
    loadingMessages = true;
    try {
      const page = await api.chatMessages(email, space.name, token);
      if (selected?.name !== space.name) return;
      // The API returns newest first; show oldest first like Chat on the web.
      const older = [...page.messages].reverse();
      messages = token ? [...older, ...messages] : older;
      nextToken = page.next_page_token ?? undefined;
      error = "";
    } catch (e) {
      error = errorText(e);
    } finally {
      loadingMessages = false;
    }
  }

  async function loadOlder() {
    if (selected && nextToken) await load(selected, nextToken);
  }

  /** Links go to Chrome like links in mail, not into this window. */
  function openLinks(ev: MouseEvent) {
    const a = (ev.target as HTMLElement).closest("a[data-url]");
    if (!a) return;
    ev.preventDefault();
    api.openLink(email, a.getAttribute("data-url")!).catch((e) => (error = errorText(e)));
  }

  const rooms = $derived(spaces.filter((s) => s.kind === "space"));
  const dms = $derived(spaces.filter((s) => s.kind === "dm"));

  /** Consecutive messages from one sender within 5 minutes are grouped, as in Chat. */
  function grouped(i: number): boolean {
    const p = messages[i - 1];
    const m = messages[i];
    return !!p && p.sender_id === m.sender_id && m.time - p.time < 5 * 60_000;
  }
  function dayChanged(i: number): boolean {
    return i === 0 || new Date(messages[i - 1].time).toDateString() !== new Date(messages[i].time).toDateString();
  }
</script>

{#snippet spaceItem(s: ChatSpace)}
  <button class="space" class:active={selected?.name === s.name} onclick={() => select(s)} title={s.title}>
    <span class="avatar sm" style:background={avatarColor(s.title)}>{s.title[0]}</span>
    <span class="title">{s.title}</span>
  </button>
{/snippet}

<div class="chat">
  <aside class="spaces">
    <div class="bar">
      <h2>チャット</h2>
      <button class="icon-btn" title="更新" onclick={loadSpaces}><Icon name="refresh" /></button>
    </div>
    {#if loadingSpaces}<p class="muted pad">読み込み中…</p>{/if}
    {#if dms.length}<h3>ダイレクト メッセージ</h3>{/if}
    {#each dms as s (s.name)}{@render spaceItem(s)}{/each}
    {#if rooms.length}<h3>スペース</h3>{/if}
    {#each rooms as s (s.name)}{@render spaceItem(s)}{/each}
  </aside>

  <section class="conv">
    {#if error}<ErrorBanner message={error} />{/if}
    {#if !selected}
      <div class="empty muted">左の一覧からチャットを選んでください</div>
    {:else}
      <div class="bar"><h2>{selected.title}</h2></div>
      <div class="messages" bind:this={scroller}>
        {#if nextToken}
          <button class="pill-btn older" onclick={loadOlder} disabled={loadingMessages}>
            {loadingMessages ? "読み込み中…" : "さらに古いメッセージを読み込む"}
          </button>
        {/if}
        {#each messages as m, i (m.name)}
          {#if dayChanged(i)}
            <div class="day">{new Date(m.time).toLocaleDateString("ja-JP", { year: "numeric", month: "long", day: "numeric", weekday: "short" })}</div>
          {/if}
          <div class="msg" class:cont={grouped(i)}>
            {#if !grouped(i)}
              <span class="avatar" style:background={avatarColor(m.sender_id || m.sender)}>{m.sender[0]}</span>
            {:else}
              <span class="avatar-gap"></span>
            {/if}
            <div class="body">
              {#if !grouped(i)}
                <div class="meta">
                  <strong>{m.sender}</strong>
                  <span class="time" title={formatFullDate(m.time)}>{formatListDate(m.time)}</span>
                </div>
              {/if}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="text" onclick={openLinks}>{@html chatHtml(m.formatted_text, m.mentions)}{#if m.attachments}<span class="muted">（添付ファイル {m.attachments} 件）</span>{/if}</div>
            </div>
          </div>
        {:else}
          {#if !loadingMessages}<p class="muted pad">メッセージはありません。</p>{/if}
        {/each}
        {#if loadingMessages && !messages.length}<p class="muted pad">読み込み中…</p>{/if}
      </div>
    {/if}
  </section>
</div>

<style>
  .chat {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    height: 100%;
    min-height: 0;
  }
  .spaces {
    border-right: 1px solid var(--divider);
    overflow-y: auto;
    min-height: 0;
    padding-bottom: 12px;
  }
  .conv {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px 8px 16px;
    border-bottom: 1px solid var(--divider);
  }
  h2 {
    font-size: 16px;
    font-weight: 500;
    margin: 0;
  }
  h3 {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-2);
    margin: 12px 16px 4px;
  }
  .space {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 16px;
    text-align: left;
  }
  .space:hover {
    background: var(--hover);
  }
  .space.active {
    background: var(--nav-active);
    color: var(--nav-active-text);
    font-weight: 600;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .avatar {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #fff;
    flex-shrink: 0;
    font-weight: 500;
  }
  .avatar.sm {
    width: 28px;
    height: 28px;
    font-size: 13px;
  }
  .avatar-gap {
    width: 36px;
    flex-shrink: 0;
  }
  .messages {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
    padding: 12px 16px;
  }
  .older {
    display: block;
    margin: 0 auto 12px;
  }
  .day {
    text-align: center;
    color: var(--text-2);
    font-size: 12px;
    margin: 16px 0 8px;
  }
  .msg {
    display: flex;
    gap: 12px;
    padding: 6px 0;
  }
  .msg.cont {
    padding-top: 0;
  }
  .body {
    min-width: 0;
  }
  .meta {
    display: flex;
    gap: 8px;
    align-items: baseline;
    font-size: 14px;
  }
  .time {
    color: var(--text-3);
    font-size: 12px;
  }
  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 14px;
    line-height: 1.5;
  }
  .text :global(a) {
    color: var(--accent);
    text-decoration: underline;
  }
  .text :global(code),
  .text :global(pre) {
    background: var(--page);
    border-radius: 4px;
    font-family: Consolas, monospace;
    font-size: 13px;
  }
  .text :global(code) {
    padding: 1px 4px;
  }
  .text :global(pre) {
    padding: 8px 12px;
    margin: 4px 0;
    white-space: pre-wrap;
  }
  .text :global(.mention) {
    background: var(--nav-active);
    color: var(--nav-active-text);
    border-radius: 4px;
    padding: 0 3px;
  }
  .muted {
    color: var(--text-3);
  }
  .pad {
    padding: 8px 16px;
  }
  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
  }
</style>
