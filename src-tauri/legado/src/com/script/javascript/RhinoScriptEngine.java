package com.script.javascript;

import javax.script.AbstractScriptEngine;
import javax.script.Bindings;
import javax.script.ScriptContext;
import javax.script.ScriptException;
import javax.script.SimpleBindings;
import javax.script.ScriptEngineFactory;
import io.legado.app.data.entities.BookSource;
import io.legado.app.model.analyzeRule.AnalyzeRule;
import io.legado.app.model.analyzeRule.AnalyzeUrl;
import io.legado.app.help.JsExtensions;
import io.legado.app.help.CacheManager;
import io.legado.app.help.http.CookieStore;
import io.legado.app.help.http.StrResponse;
import org.mozilla.javascript.lc.type.TypeInfo;
import java.io.IOException;
import java.io.Reader;
import java.lang.management.ManagementFactory;
import java.lang.management.ThreadMXBean;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.mozilla.javascript.BaseFunction;
import org.mozilla.javascript.Context;
import org.mozilla.javascript.ContextFactory;
import org.mozilla.javascript.ImporterTopLevel;
import org.mozilla.javascript.NativeJavaClass;
import org.mozilla.javascript.NativeJavaObject;
import org.mozilla.javascript.NativeJavaArray;
import org.mozilla.javascript.Scriptable;
import org.mozilla.javascript.ScriptableObject;
import org.mozilla.javascript.Undefined;
import org.mozilla.javascript.WrapFactory;
import org.mozilla.javascript.Wrapper;

// Overrides only the legacy script host; AnalyzeRule, XPath, Jsoup and JSONPath remain upstream code.
public final class RhinoScriptEngine extends AbstractScriptEngine {
    private static final Set<String> CLASSES = Set.of(
        "java.lang.String", "java.lang.Boolean", "java.lang.Byte", "java.lang.Short",
        "java.lang.Integer", "java.lang.Long", "java.lang.Float", "java.lang.Double",
        "java.math.BigInteger", "java.util.ArrayList", "java.util.Arrays", "java.util.Base64", "java.util.Base64$Encoder", "java.util.Base64$Decoder",
        "java.security.MessageDigest", "java.security.KeyFactory",
        "java.security.spec.PKCS8EncodedKeySpec", "java.security.spec.X509EncodedKeySpec",
        "javax.crypto.Mac", "javax.crypto.Cipher", "javax.crypto.spec.SecretKeySpec",
        "javax.crypto.spec.IvParameterSpec", "org.jsoup.Jsoup",
        "org.jsoup.select.Elements", "org.jsoup.nodes.Element"
    );
    private static final Set<String> HOST = Set.of(
        "get", "put", "getString", "getStringList", "getElement", "getElements",
        "book", "chapter", "source", "baseUrl", "nextChapterUrl", "getSource",
        "base64Decode", "base64DecodeToByteArray", "base64Encode", "md5Encode", "md5Encode16",
        "timeFormat", "timeFormatUTC", "utf8ToGbk", "encodeURI", "htmlFormat", "randomUUID",
        "getWebViewUA", "HMacBase64", "t2s", "s2t", "androidId", "toNumChapter",
        "aesDecodeToByteArray", "aesDecodeToString", "aesBase64DecodeToByteArray", "aesBase64DecodeToString",
        "aesEncodeToByteArray", "aesEncodeToString", "aesEncodeToBase64ByteArray", "aesEncodeToBase64String",
        "desDecodeToString", "desBase64DecodeToString", "desEncodeToString", "desEncodeToBase64String",
          "digestHex", "digestBase64Str", "ajax", "connect", "getCookie", "post",
          "toast", "longToast", "log", "logType"
    );
    private static final Set<String> ENTITY = Set.of(
        "name", "author", "bookUrl", "origin", "originName", "kind", "coverUrl", "intro", "wordCount",
        "tocUrl", "latestChapterTitle", "title", "url", "index", "type", "durChapterIndex",
        "bookSourceUrl", "bookSourceName", "bookSourceType", "bookSourceComment", "key", "variable",
        "variableMap", "getKey", "getVariable", "putVariable", "setVariable", "getVariableMap", "get", "put"
    );
    private static final Set<String> DOM = Set.of(
        "attr", "text", "ownText", "html", "outerHtml", "select", "selectFirst", "children", "child",
        "parent", "parents", "tagName", "id", "className", "hasClass", "hasAttr", "val", "data",
        "remove", "empty", "first", "last", "get", "size", "toArray", "iterator", "hasNext", "next",
        "eachText", "eachAttr", "getElementsByTag", "getElementsByClass", "getElementById", "toString",
        "add", "addAll"
    );
    private static final Set<String> COLLECTION = Set.of(
        "get", "put", "size", "isEmpty", "contains", "containsKey", "keySet", "values", "entrySet",
        "getKey", "getValue", "toArray", "iterator", "hasNext", "next", "toString"
    );
    private static final Set<String> CRYPTO = Set.of(
        "getInstance", "getEncoder", "getDecoder", "getUrlEncoder", "getUrlDecoder", "getMimeEncoder",
        "getMimeDecoder", "withoutPadding", "encode", "encodeToString", "decode", "init", "update", "doFinal",
        "digest", "reset", "generatePrivate", "generatePublic", "getEncoded", "getFormat", "getAlgorithm",
        "ENCRYPT_MODE", "DECRYPT_MODE", "PUBLIC_KEY", "PRIVATE_KEY", "SECRET_KEY"
    );
    private static final ThreadMXBean THREADS = ManagementFactory.getThreadMXBean();
    private static final boolean CPU_CLOCK = THREADS.isCurrentThreadCpuTimeSupported() && THREADS.isThreadCpuTimeEnabled();
    private static final ThreadLocal<Long> DEADLINE = new ThreadLocal<>();
    private static final ThreadLocal<Boolean> WRAPPING = ThreadLocal.withInitial(() -> false);
    private static final ContextFactory FACTORY = new ContextFactory() {
        @Override protected Context makeContext() {
            Context cx = super.makeContext();
            cx.setClassShutter(name -> WRAPPING.get() || CLASSES.contains(name));
            cx.setWrapFactory(new SafeWrapFactory());
            cx.setInstructionObserverThreshold(10000);
            cx.setGenerateObserverCount(true);
            // Interpreted Rhino guarantees instruction callbacks; JVM code still uses the selected JIT policy.
            cx.setOptimizationLevel(-1);
            cx.setMaximumInterpreterStackDepth(256);
            return cx;
        }
        @Override protected void observeInstructionCount(Context cx, int count) {
            Long deadline = DEADLINE.get();
            if (deadline == null || scriptTime() >= deadline) throw new ScriptLimitException();
        }
    };

    private static long scriptTime() {
        // Network waits are bounded by the Rust host's request deadline.
        return CPU_CLOCK ? THREADS.getCurrentThreadCpuTime() : System.nanoTime();
    }

    private static boolean allowed(Object object, String name) {
        if (name.equals("getClass") || name.equals("class") || name.equals("classLoader")) return false;
        if (object instanceof CacheManager) return Set.of("get", "put", "getInt", "getLong", "getDouble", "getFloat", "getByteArray", "putFile", "getFile", "delete").contains(name);
        if (object instanceof CookieStore) return Set.of("getCookie", "setCookie", "replaceCookie", "removeCookie", "cookieToMap", "mapToCookie").contains(name);
        if (object instanceof StrResponse) return Set.of("body", "url", "getBody", "getUrl", "code", "message", "headers", "isSuccessful", "raw").contains(name);
        if (object instanceof okhttp3.Response) return Set.of("request", "code", "message", "header", "headers", "isRedirect", "isSuccessful", "toString").contains(name);
        if (object instanceof okhttp3.Request) return Set.of("url", "method", "header", "headers", "toString").contains(name);
        if (object instanceof okhttp3.HttpUrl) return Set.of("toString", "encodedPath", "host", "scheme", "query").contains(name);
        if (object instanceof okhttp3.Headers) return Set.of("get", "values", "names", "size", "toMultimap").contains(name);
        if (object instanceof java.net.URL) return name.equals("toString");
        if (object instanceof JsExtensions && HOST.contains(name)) return true;
        if (object instanceof moyu.legado.HttpResponse) return Set.of("statusCode", "statusMessage", "charset", "contentType", "parse", "body", "bodyAsBytes", "bufferUp", "url", "method", "header", "headers", "hasHeader", "hasHeaderWithValue", "multiHeaders", "cookie", "cookies", "hasCookie").contains(name);
        if (object.getClass().getName().startsWith("io.legado.app.data.entities.")) return ENTITY.contains(name);
        if (object.getClass().getName().startsWith("org.jsoup.")) return DOM.contains(name);
        if (object instanceof ArrayList<?> && name.equals("add")) return true;
        if (object instanceof List<?> || object instanceof Map<?, ?> || object instanceof java.util.Iterator<?>
                || object instanceof java.util.Set<?> || object instanceof Map.Entry<?, ?>) return COLLECTION.contains(name);
        if (object instanceof String) return Set.of("getBytes", "length", "charAt", "substring", "replace", "replaceAll",
            "split", "trim", "toLowerCase", "toUpperCase", "equals", "contains", "startsWith", "endsWith",
            "indexOf", "lastIndexOf", "isEmpty", "matches", "concat", "toString").contains(name);
        if (object instanceof java.math.BigInteger) return Set.of("toString", "toByteArray", "modPow", "add", "subtract", "multiply", "divide", "mod", "bitLength").contains(name);
        if (object instanceof Number || object instanceof Boolean) return name.equals("toString");
        return CRYPTO.contains(name) && (CLASSES.contains(object.getClass().getName())
            || object instanceof java.security.Key || object instanceof java.security.MessageDigest
            || object instanceof java.security.KeyFactory || object instanceof javax.crypto.Mac || object instanceof javax.crypto.Cipher);
    }

    private static final class SafeObject extends NativeJavaObject {
        SafeObject(Scriptable scope, Object object, TypeInfo staticType) { super(scope, object, staticType); }
        @Override public Object get(String name, Scriptable start) {
            if (unwrap() instanceof JsExtensions && Set.of("lang", "util", "math", "security").contains(name)) {
                Scriptable packages = (Scriptable) ScriptableObject.getProperty(getParentScope(), "Packages");
                Scriptable javaPackage = (Scriptable) ScriptableObject.getProperty(packages, "java");
                return ScriptableObject.getProperty(javaPackage, name);
            }
            if (!allowed(unwrap(), name)) return Scriptable.NOT_FOUND;
            return super.get(name, start);
        }
        @Override public boolean has(String name, Scriptable start) { return allowed(unwrap(), name) && super.has(name, start); }
        @Override public boolean has(int index, Scriptable start) {
            Object raw = unwrap();
            if (raw instanceof List<?> list) return index >= 0 && index < list.size();
            return super.has(index, start);
        }
        @Override public Object get(int index, Scriptable start) {
            Object raw = unwrap();
            if (raw instanceof List<?> list) {
                if (index < 0 || index >= list.size()) return Undefined.instance;
                return Context.javaToJS(list.get(index), getParentScope());
            }
            return super.get(index, start);
        }
        @Override public void put(String name, Scriptable start, Object value) {
            if (!allowed(unwrap(), name)) throw new SecurityException("书源脚本不允许写入Java成员: " + name);
            super.put(name, start, value);
        }
        @Override public Object[] getIds() { return java.util.Arrays.stream(super.getIds()).filter(id -> id instanceof String && allowed(unwrap(), (String) id)).toArray(); }
    }

    private static final class SafeArray extends NativeJavaArray {
        SafeArray(Scriptable scope, Object array) { super(scope, array); }
        @Override public Object get(String name, Scriptable start) { return name.equals("length") ? super.get(name, start) : Scriptable.NOT_FOUND; }
        @Override public boolean has(String name, Scriptable start) { return name.equals("length"); }
    }

    private static final class SafeClass extends NativeJavaClass {
        private final Class<?> type;
        SafeClass(Scriptable scope, Class<?> type) { super(scope, type); this.type = type; }
        @Override public Scriptable construct(Context cx, Scriptable scope, Object[] args) {
            if (type == ArrayList.class && args.length != 0) {
                throw new SecurityException("书源脚本只能用无参构造创建ArrayList");
            }
            return super.construct(cx, scope, args);
        }
        @Override public Object get(String name, Scriptable start) {
            if (type == org.jsoup.Jsoup.class) {
                if (!Set.of("parse", "parseBodyFragment").contains(name)) return Scriptable.NOT_FOUND;
                // Jsoup.parse(URL, timeout) performs network I/O; only string overloads are safe.
                return new BaseFunction() {
                    @Override public Object call(Context cx, Scriptable scope, Scriptable self, Object[] args) {
                        if (args.length < 1 || args.length > 2) throw new SecurityException("Jsoup只允许解析字符串");
                        String[] values = new String[args.length];
                        for (int i = 0; i < args.length; i++) {
                            Object value = args[i] instanceof Wrapper ? ((Wrapper) args[i]).unwrap() : args[i];
                            if (!(value instanceof CharSequence)) throw new SecurityException("Jsoup不允许读取URL、文件或流");
                            values[i] = value.toString();
                            if (values[i].getBytes(StandardCharsets.UTF_8).length > 2 * 1024 * 1024) throw new SecurityException("Jsoup输入超过2MiB限制");
                        }
                        String base = args.length == 2 ? values[1] : "";
                        return Context.javaToJS(name.equals("parse") ? org.jsoup.Jsoup.parse(values[0], base) : org.jsoup.Jsoup.parseBodyFragment(values[0], base), scope);
                    }
                };
            }
            if (type == String.class) return name.equals("valueOf") ? super.get(name, start) : Scriptable.NOT_FOUND;
            if (type == java.util.Arrays.class) return Set.of("copyOfRange", "copyOf", "equals", "toString").contains(name) ? super.get(name, start) : Scriptable.NOT_FOUND;
            return CRYPTO.contains(name) ? super.get(name, start) : Scriptable.NOT_FOUND;
        }
    }

    private static final class SafeWrapFactory extends WrapFactory {
        SafeWrapFactory() {
            setJavaPrimitiveWrap(false);
        }
        @Override public Object wrap(Context cx, Scriptable scope, Object object, TypeInfo staticType) {
            if (object != null && object.getClass().isArray()) {
                boolean previous = WRAPPING.get();
                WRAPPING.set(true);
                try { return new SafeArray(scope, object); }
                finally { WRAPPING.set(previous); }
            }
            return super.wrap(cx, scope, object, staticType);
        }
        @Override public Scriptable wrapAsJavaObject(Context cx, Scriptable scope, Object object, TypeInfo staticType) {
            if (object instanceof Class<?> || object instanceof ClassLoader || object instanceof java.lang.reflect.Member) {
                throw new SecurityException("书源脚本不允许Java反射或类加载器");
            }
            boolean previous = WRAPPING.get();
            WRAPPING.set(true);
            try { return new SafeObject(scope, object, staticType); }
            finally { WRAPPING.set(previous); }
        }
        @Override public Scriptable wrapJavaClass(Context cx, Scriptable scope, Class<?> type) {
            if (!CLASSES.contains(type.getName())) throw new SecurityException("书源脚本不允许Java类: " + type.getName());
            return new SafeClass(scope, type);
        }
    }

    private static final class ScriptLimitException extends RuntimeException {
        ScriptLimitException() { super("书源JavaScript超过2秒限制"); }
    }

    @Override public Bindings createBindings() { return new SimpleBindings(); }
    @Override public ScriptEngineFactory getFactory() { return null; }

    @Override public Object eval(String script, ScriptContext scriptContext) throws ScriptException {
        Bindings bindings = scriptContext.getBindings(ScriptContext.ENGINE_SCOPE);
        String library = bindings.get("source") instanceof BookSource source ? source.getJsLib() : null;
        long bytes = script.getBytes(StandardCharsets.UTF_8).length;
        if (library != null) bytes += library.getBytes(StandardCharsets.UTF_8).length;
        if (bytes > 128 * 1024) throw new ScriptException("书源脚本与脚本库合计超过128KiB限制");
        Long previous = DEADLINE.get();
        if (previous == null) DEADLINE.set(scriptTime() + 2_000_000_000L);
        try {
            return FACTORY.call(cx -> {
                Scriptable scope = new ImporterTopLevel(cx);
                ScriptableObject.deleteProperty(scope, "JavaAdapter");
                ScriptableObject.deleteProperty(scope, "getClass");
                for (Map.Entry<String, Object> entry : bindings.entrySet()) {
                    String key = entry.getKey();
                    Object value = Context.javaToJS(entry.getValue(), scope);
                    if ("java".equals(key)) {
                        ScriptableObject.defineProperty(scope, "java", value, ScriptableObject.READONLY | ScriptableObject.PERMANENT);
                    } else {
                        ScriptableObject.putProperty(scope, key, value);
                    }
                }
                BaseFunction print = new BaseFunction() {
                    @Override public Object call(Context context, Scriptable callScope, Scriptable self, Object[] args) {
                        if (args.length > 0) System.err.println(Context.toString(args[0]).substring(0, Math.min(512, Context.toString(args[0]).length())));
                        return Undefined.instance;
                    }
                };
                ScriptableObject.putProperty(scope, "print", print);
                ScriptableObject.putProperty(scope, "println", print);
                if (library != null && !library.isBlank()) {
                    cx.evaluateString(scope, library, "book-source-library", 1, null);
                }
                Object result = cx.evaluateString(scope, script, "book-source", 1, null);
                if (result instanceof Wrapper) result = ((Wrapper) result).unwrap();
                return result instanceof Undefined ? null : result;
            });
        } catch (RuntimeException e) {
            throw new ScriptException(e);
        } finally {
            if (previous == null) DEADLINE.remove();
        }
    }

    @Override public Object eval(Reader reader, ScriptContext scriptContext) throws ScriptException {
        StringBuilder script = new StringBuilder();
        char[] buffer = new char[4096];
        try {
            int length;
            while ((length = reader.read(buffer)) != -1) {
                script.append(buffer, 0, length);
                if (script.length() > 128 * 1024) throw new ScriptException("书源脚本超过128KiB限制");
            }
        } catch (IOException e) { throw new ScriptException(e); }
        return eval(script.toString(), scriptContext);
    }
}
