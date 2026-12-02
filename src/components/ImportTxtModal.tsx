import { useState, useRef } from "react";
import { importLocalTxt } from "../api/client";
import type { Book } from "../api/types";

type Props = {
  isOpen: boolean;
  onClose: () => void;
  onSuccess: (book: Book) => void;
};

export default function ImportTxtModal({ isOpen, onClose, onSuccess }: Props) {
  const [file, setFile] = useState<File | null>(null);
  const [bookName, setBookName] = useState("");
  const [author, setAuthor] = useState("本地导入");
  const [fileContent, setFileContent] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [isDragging, setIsDragging] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  if (!isOpen) return null;

  const handleFileProcess = async (selectedFile: File) => {
    if (!selectedFile.name.toLowerCase().endsWith(".txt")) {
      setError("仅支持导入 .txt 纯文本文件");
      return;
    }
    setError("");
    setFile(selectedFile);

    // 默认书名为文件名去除扩展名
    const defaultName = selectedFile.name.replace(/\.[^/.]+$/, "");
    setBookName(defaultName);

    try {
      const buffer = await selectedFile.arrayBuffer();
      // 智能编码检测：优先 UTF-8，若包含大量乱码或解码异常则回退 GBK
      let text = "";
      try {
        const utf8Decoder = new TextDecoder("utf-8", { fatal: true });
        text = utf8Decoder.decode(buffer);
      } catch {
        const gbkDecoder = new TextDecoder("gbk");
        text = gbkDecoder.decode(buffer);
      }
      setFileContent(text);
    } catch (e) {
      setError(e instanceof Error ? e.message : "读取文件失败");
    }
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    if (e.dataTransfer.files && e.dataTransfer.files[0]) {
      handleFileProcess(e.dataTransfer.files[0]);
    }
  };

  const handleSubmit = async () => {
    if (!fileContent.trim()) {
      setError("文件内容为空或尚未读取完成");
      return;
    }
    setLoading(true);
    setError("");
    try {
      const newBook = await importLocalTxt({
        name: bookName.trim() || file?.name || "未命名本地书",
        author: author.trim() || "本地导入",
        content: fileContent,
      });
      onSuccess(newBook);
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : "导入失败");
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="modal-overlay" onClick={() => !loading && onClose()}>
      <div
        className="modal-content import-txt-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="import-modal-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <h3 id="import-modal-title">导入本地 TXT 小说</h3>
          <button
            type="button"
            className="btn secondary small close-btn"
            onClick={onClose}
            disabled={loading}
          >
            ✕
          </button>
        </div>

        <div className="modal-body import-modal-body">
          {!file ? (
            <div
              className={`dropzone ${isDragging ? "dragging" : ""}`}
              onDragOver={(e) => {
                e.preventDefault();
                setIsDragging(true);
              }}
              onDragLeave={() => setIsDragging(false)}
              onDrop={handleDrop}
              onClick={() => fileInputRef.current?.click()}
            >
              <div className="dropzone-icon">📄</div>
              <h4>点击选择或将 TXT 文件拖拽到此处</h4>
              <p className="dropzone-tip">
                支持 UTF-8 / GBK 编码自动识别，智能正则自动识别章回目录
              </p>
              <input
                ref={fileInputRef}
                type="file"
                accept=".txt"
                style={{ display: "none" }}
                onChange={(e) => {
                  if (e.target.files?.[0]) handleFileProcess(e.target.files[0]);
                }}
              />
            </div>
          ) : (
            <div className="import-form">
              <div className="import-file-meta">
                <span className="file-icon">📁</span>
                <span className="file-name" title={file.name}>
                  {file.name}
                </span>
                <span className="file-size">
                  ({(file.size / 1024 / 1024).toFixed(2)} MB, 约 {fileContent.length.toLocaleString()} 字)
                </span>
                <button
                  type="button"
                  className="btn secondary small btn-repick"
                  onClick={() => {
                    setFile(null);
                    setFileContent("");
                  }}
                  disabled={loading}
                >
                  重新选择
                </button>
              </div>

              <div className="form-item">
                <label htmlFor="book-name-input">书籍名称：</label>
                <input
                  id="book-name-input"
                  type="text"
                  value={bookName}
                  onChange={(e) => setBookName(e.target.value)}
                  placeholder="请输入书名"
                  disabled={loading}
                />
              </div>

              <div className="form-item">
                <label htmlFor="book-author-input">作者署名：</label>
                <input
                  id="book-author-input"
                  type="text"
                  value={author}
                  onChange={(e) => setAuthor(e.target.value)}
                  placeholder="作者（可选）"
                  disabled={loading}
                />
              </div>

              <div className="import-tip-box">
                <p>💡 <b>智能解析特性</b>：</p>
                <ul>
                  <li>自动匹配 “第X章”、“第X回”、“Chapter X”、“序章” 等多种章名</li>
                  <li>全本正文将直接离线持久化入库，无需网络即享极致摸鱼拟态阅读</li>
                </ul>
              </div>
            </div>
          )}

          {error && <p className="import-error-msg">⚠️ {error}</p>}
        </div>

        <div className="modal-footer">
          <button
            type="button"
            className="btn secondary"
            onClick={onClose}
            disabled={loading}
          >
            取消
          </button>
          <button
            type="button"
            className="btn primary"
            onClick={handleSubmit}
            disabled={!file || !fileContent || loading}
          >
            {loading ? "智能切卷入库中…" : "立即导入书架"}
          </button>
        </div>
      </div>
    </div>
  );
}
