<script setup lang="ts">
import { computed, ref } from "vue";
import {
  ArrowDown,
  ArrowUp,
  ClipboardPaste,
  FilePlus2,
  FileText,
  FolderUp,
  Inbox,
  LoaderCircle,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from "@lucide/vue";
import DesktopFileRow from "@/components/DesktopFileRow.vue";
import type { DesktopItem } from "@/types";
import { formatBytes } from "@/utils/format";
import {
  DEFAULT_FILE_SORT,
  type FileSortKey,
  type FileSortState,
  nextSortState,
  sortFiles,
} from "@/utils/fileSort";

const props = defineProps<{
  items: readonly DesktopItem[];
  busy: string;
  dragActive: boolean;
  /** 清单概览卡移除后，原位/接收的分类汇总并入副标题这一行。 */
  linkedCount: number;
  receivedCount: number;
  inboxCount?: number;
}>();

const emit = defineEmits<{
  refresh: [];
  reveal: [id: string];
  unshare: [id: string];
  copyNote: [id: string];
  writeNote: [];
  paste: [];
  choose: [];
  clear: [];
}>();

const sortState = ref<FileSortState>({ ...DEFAULT_FILE_SORT });

const sortedItems = computed(() => sortFiles(props.items, sortState.value));

const totalSize = computed(() =>
  formatBytes(props.items.reduce((total, item) => total + item.size, 0)),
);

const actionsBusy = computed(() => Boolean(props.busy))

const totalDownloads = computed(() =>
  props.items.reduce((total, item) => total + (item.download_count ?? 0), 0),
);

function toggleSort(key: FileSortKey) {
  sortState.value = nextSortState(sortState.value, key);
}

function sortIcon(key: FileSortKey) {
  if (sortState.value.key !== key) return null;
  return sortState.value.direction === "asc" ? ArrowUp : ArrowDown;
}
</script>

<template>
  <section
    class="desktop-file-list"
    :class="{ 'drag-active': props.dragActive }"
    aria-labelledby="desktop-list-title">
    <!-- 拖放条压成一行：拖拽入口要「够大够明显」，但不需要 108px 的纵向排场 -->
    <div class="drop-zone">
      <span class="drop-icon" aria-hidden="true">
        <FolderUp :size="16" :stroke-width="1.7" />
      </span>
      <p class="drop-copy">拖入或按 Ctrl/⌘+V 粘贴文件 · 仅登记原始路径</p>
      <div class="drop-actions">
        <button
          class="paste-file-button"
          type="button"
          title="粘贴剪贴板中的文件或文本"
          :disabled="actionsBusy"
          @click="emit('paste')">
          <LoaderCircle v-if="props.busy === 'clipboard'" class="spin" :size="14" />
          <ClipboardPaste v-else :size="14" />
          {{ props.busy === 'clipboard' ? '读取中…' : '粘贴' }}
        </button>
        <button
          class="text-note-button"
          type="button"
          :disabled="actionsBusy"
          @click="emit('writeNote')">
          <FileText :size="14" />
          投递文本
        </button>
        <button
          class="file-pick-button"
          type="button"
          :disabled="actionsBusy"
          @click="emit('choose')">
          <LoaderCircle v-if="props.busy === 'files'" class="spin" :size="14" />
          <FilePlus2 v-else :size="14" />
          选择文件
        </button>
      </div>
    </div>

    <header class="list-header">
      <div class="list-heading">
        <h2 id="desktop-list-title">共享文件</h2>
        <p>
          {{ props.items.length }} 个文件 · {{ totalSize }} · 原位共享
          {{ props.linkedCount }} · 远程接收 {{ props.receivedCount
          }}<template v-if="props.inboxCount">
            · 本地文件 {{ props.inboxCount }}</template
          > · 下载 {{ totalDownloads }} 次
        </p>
      </div>
      <div class="list-tools">
        <!-- 安全承诺贴着清空按钮：用户准备清空前最需要看到的就是这一句；
             清单为空时按钮本就禁用，这句话也就没有意义了 -->
        <!-- 文案单独成 span：匿名文本节点 + SVG 基线会让 CJK 在 flex 胶囊里偏心 -->
        <span v-if="props.items.length > 0" class="safety-note">
          <ShieldCheck :size="13" aria-hidden="true" />
          <span>清空只移除清单，不删除原文件</span>
        </span>
        <button
          class="clear-button"
          type="button"
          :disabled="props.items.length === 0 || Boolean(props.busy)"
          :title="
            props.items.length === 0
              ? '共享清单已为空'
              : '清空共享清单（不删除磁盘文件）'
          "
          @click="emit('clear')">
          <LoaderCircle v-if="props.busy === 'clear'" class="spin" :size="14" />
          <Trash2 v-else :size="14" />
          <span>一键清空</span>
        </button>
        <button
          type="button"
          title="刷新文件状态"
          aria-label="刷新文件状态"
          @click="emit('refresh')">
          <RefreshCw :size="16" />
        </button>
      </div>
    </header>

    <!-- 列表体独立滚动：拖放条与标题工具区钉在卡顶，不随文件行滚走 -->
    <div class="list-body">
      <div v-if="props.items.length === 0" class="empty-state">
        <Inbox :size="34" :stroke-width="1.4" />
        <strong>共享清单还是空的</strong>
        <p>添加后，手机连上同一局域网即可下载。</p>
      </div>
      <template v-else>
        <div
          class="table-header"
          role="row"
          aria-label="文件列表列头，点击可排序">
          <button
            type="button"
            class="sort-header"
            :class="{ active: sortState.key === 'name' }"
            @click="toggleSort('name')">
            <span>文件名</span>
            <component :is="sortIcon('name')" v-if="sortIcon('name')" :size="12" />
          </button>
          <button
            type="button"
            class="sort-header size-column"
            :class="{ active: sortState.key === 'size' }"
            @click="toggleSort('size')">
            <span>大小</span>
            <component :is="sortIcon('size')" v-if="sortIcon('size')" :size="12" />
          </button>
          <button
            type="button"
            class="sort-header date-column"
            :class="{ active: sortState.key === 'modified' }"
            @click="toggleSort('modified')">
            <span>修改时间</span>
            <component :is="sortIcon('modified')" v-if="sortIcon('modified')" :size="12" />
          </button>
          <button
            type="button"
            class="sort-header source-column"
            :class="{ active: sortState.key === 'source' }"
            @click="toggleSort('source')">
            <span>来源</span>
            <component :is="sortIcon('source')" v-if="sortIcon('source')" :size="12" />
          </button>
          <button
            type="button"
            class="sort-header type-column"
            :class="{ active: sortState.key === 'type' }"
            title="按类型排序"
            @click="toggleSort('type')">
            <span>类型</span>
            <component :is="sortIcon('type')" v-if="sortIcon('type')" :size="12" />
          </button>
          <button
            type="button"
            class="sort-header download-column"
            :class="{ active: sortState.key === 'downloads' }"
            @click="toggleSort('downloads')">
            <span>下载</span>
            <component :is="sortIcon('downloads')" v-if="sortIcon('downloads')" :size="12" />
          </button>
          <span class="actions-column">操作</span>
        </div>
        <ul class="file-list">
          <DesktopFileRow
            v-for="item in sortedItems"
            :key="item.id"
            :item="item"
            :busy="props.busy"
            @reveal="emit('reveal', $event)"
            @unshare="emit('unshare', $event)"
            @copy="emit('copyNote', $event)" />
        </ul>
      </template>
    </div>
  </section>
</template>

<style scoped>
.desktop-file-list {
  min-width: 0;
  min-height: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--line-strong);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: 0 8px 24px rgb(31 39 28 / 5%);
  transition:
    border-color 160ms ease,
    box-shadow 160ms ease;
}
.desktop-file-list.drag-active {
  border-color: var(--acid-deep);
  box-shadow: 0 12px 34px rgb(92 122 18 / 18%);
}
/* 46px 单行拖放条（原 40px）：虚线框内缩 5px，图标 28px，与标题行同属
   「内容区的入口带」；再高就会开始侵占数据行，故只放一档。 */
.drop-zone {
  position: relative;
  flex: none;
  min-height: 46px;
  display: grid;
  grid-template-columns: 28px minmax(0, 1fr) auto;
  align-items: center;
  gap: 13px;
  padding: 12px 16px;
  border-bottom: 1px solid var(--line);
  background: var(--dock-0);
  transition: background 160ms ease;
}
.drop-zone::after {
  position: absolute;
  inset: 5px;
  border: 1px dashed var(--line-strong);
  border-radius: 9px;
  content: "";
  pointer-events: none;
}
.desktop-file-list.drag-active .drop-zone {
  background: var(--acid-wash);
}
.desktop-file-list.drag-active .drop-zone::after {
  border-color: var(--acid-deep);
}
.drop-icon {
  position: relative;
  z-index: 1;
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  border: 1px solid var(--ink);
  border-radius: 7px;
  background: var(--acid);
  color: var(--ink);
}
.drop-copy {
  position: relative;
  z-index: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  color: var(--muted);
  font-size: 13.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.drop-zone button {
  position: relative;
  z-index: 1;
  height: 32px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 0 15px;
  border: 1px solid var(--ink);
  border-radius: 7px;
  background: var(--ink);
  color: var(--paper);
  cursor: pointer;
  font: 680 13.5px/1.2 var(--font-label);
  transition:
    background 150ms ease,
    border-color 150ms ease;
}
.drop-zone button svg {
  flex: none;
  display: block;
}
.drop-zone button:hover:not(:disabled) {
  background: #343c31;
  border-color: #343c31;
}
.drop-zone button:disabled {
  cursor: wait;
  opacity: 0.55;
}
.drop-actions {
  position: relative;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}
.drop-zone .text-note-button,
.drop-zone .file-pick-button {
  border-color: var(--line-strong);
  background: var(--surface);
  color: var(--ink);
}
.drop-zone .text-note-button:hover:not(:disabled) {
  border-color: var(--info);
  background: var(--info-wash);
  color: var(--info);
}
.drop-zone .file-pick-button:hover:not(:disabled) {
  border-color: var(--acid-deep);
  background: var(--acid-wash);
  color: var(--ink);
}
/* 56px：清单标题是内容区的「页标题」，19px 时比行内的 13px 文件名只重一点，
   层级不足以撑起整张卡。放到 22px 后与拖放条、列头拉开明确的三级层次。 */
.list-header {
  flex: none;
  min-height: 56px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 18px;
  padding: 8px 16px;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
}
.list-heading h2 {
  margin: 0;
  font: 720 22px/1.1 var(--font-display);
  letter-spacing: -0.02em;
}
/* 单行省略：开关共享目录会增减「本地文件 N」等统计段，换行会撑高标题区并把列表顶下去 */
.list-heading p {
  margin: 5px 0 0;
  overflow: hidden;
  color: var(--muted);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.list-tools {
  display: flex;
  align-items: center;
  gap: 11px;
}
.list-tools button {
  width: 32px;
  height: 32px;
  display: grid;
  place-items: center;
  border: 1px solid var(--line-strong);
  border-radius: 7px;
  background: #fff;
  color: var(--ink);
  cursor: pointer;
}
.list-tools button:hover {
  border-color: var(--ink);
  background: var(--ink);
  color: var(--paper);
}
/* 清空是低频破坏性操作，常态用中性描边与普通文字色——不能用危险色抢注意力，
   否则会与「移除共享不会删除原文件」的核心承诺相互矛盾（用户会以为要删盘上文件）。
   危险色只在 hover 悬停、即用户真的准备点下去时才出现。
   inline-flex 会覆盖基按钮的 grid/place-items，必须补 align/justify。 */
.list-tools .clear-button {
  /* 固定最小宽度 + 禁止换行：避免工具区变窄时「一键清空」折行撑高 */
  min-width: 96px;
  width: auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 0 11px;
  color: var(--muted);
  font: 650 12.5px/1 var(--font-label);
  white-space: nowrap;
  flex-shrink: 0;
}
.list-tools .clear-button span {
  white-space: nowrap;
}
.list-tools .clear-button svg {
  flex: none;
  display: block;
}
.list-tools .clear-button:hover:not(:disabled) {
  border-color: var(--signal);
  background: var(--signal);
  color: #fff;
}
.list-tools .clear-button:disabled {
  cursor: not-allowed;
  opacity: 0.45;
}
/* 安全承诺：acid-wash 洗色底 + acid-deep 文字（已加深到 5.84:1，过 AA）
   文案用独立 flex 子项 + svg display:block，避免 CJK 匿名文本/基线造成的垂直偏心 */
.safety-note {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 6px 10px;
  border-radius: 6px;
  background: var(--acid-wash);
  color: var(--acid-deep);
  font: 650 11.5px var(--font-label);
  white-space: nowrap;
}
.safety-note svg {
  flex: none;
  display: block;
}
.safety-note > span {
  display: block;
}
/* 卡内唯一滚动区：左右栏独立滚动时只滚文件行，不带动整页 */
.list-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}
.list-body::-webkit-scrollbar {
  width: 6px;
}
.table-header {
  position: sticky;
  top: 0;
  z-index: 1;
  display: grid;
  grid-template-columns:
    minmax(220px, 1.35fr) minmax(72px, 0.38fr) 132px minmax(88px, 0.42fr)
    minmax(64px, 0.32fr) 64px 102px;
  align-items: center;
  gap: 12px;
  padding: 8px 16px;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
  color: var(--muted);
  font-size: 12.5px;
  line-height: 1.3;
}
.sort-header,
.actions-column {
  min-width: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 0;
  border: 0;
  background: transparent;
  color: inherit;
  cursor: pointer;
  font: inherit;
  text-align: left;
}
.actions-column {
  justify-content: flex-end;
  cursor: default;
}
.sort-header svg {
  flex: none;
  display: block;
}
.sort-header:hover,
.sort-header.active {
  color: var(--ink);
}
.table-header .size-column,
.table-header .download-column {
  justify-content: flex-start;
}
.file-list {
  margin: 0;
  padding: 0;
  list-style: none;
}
.empty-state {
  min-height: 100%;
  display: grid;
  place-content: center;
  justify-items: center;
  padding: 40px 24px;
  color: var(--muted);
  text-align: center;
}
.empty-state strong {
  margin-top: 14px;
  color: var(--ink);
  font: 700 19px/1 var(--font-display);
}
.empty-state p {
  margin: 10px 20px 0;
  font-size: 14px;
}
.spin {
  animation: spin 1s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 1200px) {
  .table-header {
    grid-template-columns: minmax(220px, 1fr) 88px 96px 72px 64px 102px;
    gap: 12px;
  }
  .date-column {
    display: none;
  }
}
@media (max-width: 900px) {
  .list-header {
    padding-right: 14px;
    padding-left: 14px;
  }
  .list-tools {
    gap: 8px;
  }
  .safety-note {
    display: none;
  }
  .table-header {
    grid-template-columns: minmax(220px, 1fr) 88px 72px 64px 102px;
    gap: 12px;
    padding-right: 14px;
    padding-left: 14px;
  }
  .source-column,
  .type-column {
    display: none;
  }
}
@media (max-width: 720px) {
  .drop-copy {
    font-size: 13px;
  }
  .list-header {
    flex-wrap: wrap;
    row-gap: 8px;
  }
  .list-heading h2 {
    font-size: 19px;
  }
}
@media (max-width: 640px) {
  .drop-zone {
    grid-template-columns: 28px minmax(0, 1fr);
    gap: 11px;
    padding: 9px 14px;
  }
  .drop-zone::after {
    inset: 5px;
  }
  .drop-actions {
    grid-column: 2;
    justify-self: start;
    flex-wrap: wrap;
  }
  .drop-copy {
    white-space: normal;
    line-height: 1.45;
  }
  .table-header {
    display: none;
  }
}
@media (max-width: 560px) {
  .list-header {
    min-height: 48px;
    padding: 6px 13px;
  }
  .list-heading h2 {
    font-size: 17px;
  }
  .list-heading p {
    font-size: 12px;
  }
  .list-tools button {
    width: 30px;
    height: 30px;
  }
  .empty-state strong {
    font-size: 17px;
  }
  .empty-state p {
    font-size: 13px;
  }
}
</style>
