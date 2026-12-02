import type { Book } from "../api/types";

type Props = {
  book: Book;
  hasUpdate?: boolean;
  updateCount?: number;
  groupName?: string;
  onClick: () => void;
  onDelete: () => void;
  onEditGroup?: () => void;
};

export default function BookCard({
  book,
  hasUpdate,
  updateCount,
  groupName,
  onClick,
  onDelete,
  onEditGroup,
}: Props) {
  const cover = book.coverUrl || book.customCoverUrl;
  const firstChar = (book.name || "?").slice(0, 1);
  const progressText =
    book.totalChapterNum > 0
      ? `第 ${book.durChapterIndex + 1} / ${book.totalChapterNum} 章`
      : "尚未开始";

  return (
    <div className="book-card" onClick={onClick}>
      {hasUpdate && (
        <div className="book-update-badge" title="有新章节更新！">
          {updateCount && updateCount > 0 ? `+${updateCount}` : "更新"}
        </div>
      )}
      <button
        className="book-delete-btn"
        onClick={(e) => {
          e.stopPropagation();
          onDelete();
        }}
        title="删除"
      >
        ×
      </button>
      <div className="book-cover">
        {cover ? (
          <img src={cover} alt={book.name} loading="lazy" />
        ) : (
          <div className="cover-placeholder">{firstChar}</div>
        )}
      </div>
      <div className="book-info">
        <div className="book-name" title={book.name}>
          {book.name}
        </div>
        <div className="book-author" title={book.author}>
          {book.author}
        </div>
        <div className="book-card-footer">
          <span className="book-progress">{progressText}</span>
          <div className="book-card-tags">
            {book.origin === "local" && <span className="card-tag local">本地</span>}
            {groupName && (
              <span
                className="card-tag group"
                onClick={(e) => {
                  e.stopPropagation();
                  onEditGroup?.();
                }}
                title="点击切换分组"
              >
                {groupName}
              </span>
            )}
            {onEditGroup && (
              <button
                type="button"
                className="card-group-btn"
                onClick={(e) => {
                  e.stopPropagation();
                  onEditGroup();
                }}
                title="设置所属分组"
              >
                🏷️
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
