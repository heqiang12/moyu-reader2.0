package moyu.legado;

import com.google.gson.JsonObject;
import java.io.BufferedReader;
import java.io.StringReader;
import java.io.PrintWriter;
import java.io.StringWriter;
import io.legado.app.data.entities.BookSource;
import io.legado.app.help.CacheManager;
import io.legado.app.help.http.CookieStore;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

public final class BridgeSelfTest {
    static void equal(String expected, String actual, String name) {
        if (!expected.equals(actual)) throw new AssertionError(name + ": complete output mismatch");
    }
    static String extract(String input, String rule) {
        Bridge.Request request = new Bridge.Request();
        request.input = input;
        Bridge.Field field = new Bridge.Field();
        field.rule = rule;
        request.fields = List.of(field);
        return Bridge.batch(request).get(0).get(0);
    }
    static void denied(String rule) {
        try { extract("fixture", "@js:" + rule); }
        catch (Exception expected) { return; }
        throw new AssertionError("Unsafe host executed: " + rule);
    }
    public static void main(String[] args) throws Exception {
        if (args.length > 0) for (String name : List.of("html_search", "toc", "content", "json_search", "js_json", "js_dom", "toc_large", "content_large", "js_dom_large")) {
            JsonObject fixture = Bridge.JSON.fromJson(Files.readString(Path.of(args[0], name + ".json"), StandardCharsets.UTF_8), JsonObject.class);
            Bridge.Request request = Bridge.JSON.fromJson(fixture, Bridge.Request.class);
            List<String> actual = new ArrayList<>();
            for (List<String> row : Bridge.batch(request)) actual.addAll(row);
            equal(fixture.get("expected").getAsString(), String.join("\n", actual), name);
            System.out.println("PASS complete fixture: " + name);
        }
        equal("星空", extract("<html><body><h1>星空</h1></body></html>", "tag.h1@text"), "HTML");
        equal("星空", extract("{\"name\":\"星空\"}", "$.name"), "JSONPath");
        equal("星空", extract("{\"name\":\"星空\"}", "@js:JSON.parse(result).name;"), "JavaScript JSON");
        equal("星空", extract("<html><body><h1>星空</h1></body></html>", "@XPath://h1/text()"), "XPath");
        Bridge.Request regex = new Bridge.Request();
        regex.input = "<item>星空</item><item>远方</item>";
        regex.listRule = ":<item>(.*?)</item>";
        Bridge.Field group = new Bridge.Field();
        group.rule = "$1";
        Bridge.Field literal = new Bridge.Field();
        literal.rule = "常量";
        regex.fields = List.of(group, literal);
        equal("[[\"星空\",\"常量\"],[\"远方\",\"常量\"]]", Bridge.JSON.toJson(Bridge.batch(regex)), "all-in-one regex list mode");
        equal("frame", Bridge.frame(new BufferedReader(new StringReader("frame\n"))), "complete frame");
        for (int size : List.of(0, 8191, 8192, 8193, Bridge.MAX_FRAME_CHARS)) {
            String text = "界".repeat(size);
            BufferedReader reader = new BufferedReader(new StringReader(text + "\nnext\n"));
            equal(text, Bridge.frame(reader), "bounded frame " + size);
            equal("next", Bridge.frame(reader), "following frame " + size);
            if (Bridge.frame(reader) != null) throw new AssertionError("Expected clean EOF");
        }
        try { Bridge.frame(new BufferedReader(new StringReader("x".repeat(Bridge.MAX_FRAME_CHARS + 1) + "\n"))); throw new AssertionError("Oversized frame accepted"); }
        catch (IllegalArgumentException expected) { /* expected */ }
        try { Bridge.frame(new BufferedReader(new StringReader("incomplete"))); throw new AssertionError("Truncated frame accepted"); }
        catch (IllegalArgumentException expected) { /* expected */ }
        equal("900150983cd24fb0d6963f7d28e17f72", extract("fixture", "@js:java.md5Encode('abc');"), "native MD5");
        equal("true", extract("fixture", "@js:java.getWebViewUA().includes('Chrome/') ? 'true' : 'false';"), "getWebViewUA");
        equal("nBluMtwBdfhvSxy4konWYZ3mvuaZ5MN45oMJ7Zehpqs=", extract("fixture", "@js:java.HMacBase64('abc','HmacSHA256','key');"), "HMacBase64");
        equal("诡秘之主", extract("fixture", "@js:java.t2s('詭秘之主');"), "t2s");
        equal("secret", extract("fixture", "@js:java.put('k','id:secret'); java.get('k').match(/id:(\\w+)/)[1];"), "native JS string on Java return");
        equal("詭秘之主", extract("fixture", "@js:java.s2t('诡秘之主');"), "s2t");
        equal("first|none", extract("<ul><li>first</li></ul>", "@js:var list=java.getStringList('li@text'); var empty=java.getStringList('p@text'); String(list[0])+'|'+(empty[0]||'none');"), "Java List JS indexing");
        Bridge.Request javaList = Bridge.JSON.fromJson("""
            {"input":"fixture","listRule":"@js:var out = new Packages.java.util.ArrayList(); out.add(JSON.stringify({name:'星空'})); out;",
             "fields":[{"rule":"$.name"}]}
            """, Bridge.Request.class);
        equal("[[\"星空\"]]", Bridge.JSON.toJson(Bridge.batch(javaList)), "ArrayList rule result");
        denied("new Packages.java.util.ArrayList(1);");
        equal("ok", extract("fixture", "@js:java.toast('msg'); java.longToast('msg2'); java.log('msg3'); java.logType('msg4'); 'ok';"), "toast and log host helpers");
        BookSource kindSrc = new BookSource();
        kindSrc.setBookSourceUrl("https://source.test");
        kindSrc.setExploreUrl("@js:JSON.stringify([{title:'',url:'/skip'},{title:'玄幻',url:source.key + '/xh'}])");
        Object kindItems = WebBridge.execute("kinds", kindSrc, null, null, null, null, null, null).get("result");
        equal("[{\"title\":\"玄幻\",\"url\":\"https://source.test/xh\"}]", Bridge.JSON.toJson(kindItems), "kinds blank title and source.key");
        BookSource librarySrc = Bridge.JSON.fromJson("""
            {"bookSourceUrl":"https://source.test","jsLib":"function category(s) { return s.key + '/xh'; }",
             "exploreUrl":"@js:JSON.stringify([{title:'玄幻',url:category(source)}])"}
            """, BookSource.class);
        Object libraryKinds = WebBridge.execute("kinds", librarySrc, null, null, null, null, null, null).get("result");
        equal("[{\"title\":\"玄幻\",\"url\":\"https://source.test/xh\"}]", Bridge.JSON.toJson(libraryKinds), "kinds with jsLib");
        equal("undefined", extract("fixture", "@js:typeof category;"), "jsLib does not leak between sources");
        equal("abc", extract("fixture", "@js:java.base64Decode('YWJj');"), "native Base64");
        equal("abc", extract("fixture", "@js:org.jsoup.Jsoup.parse('<p>abc</p>').text();"), "native DOM");
        equal("t", extract("fixture", "@js:var els=new org.jsoup.select.Elements(); var a=new org.jsoup.nodes.Element('a'); a.attr('href','u'); a.text('t'); els.add(a); String(els.get(0).text());"), "jsoup Elements/Element construction");
        equal("1", extract("<a class=\"x\">hi</a>", "@js:var doc=org.jsoup.Jsoup.parse(String(result)); var els=new org.jsoup.select.Elements(); els.addAll(doc.select('a.x')); String(els.size());"), "jsoup Elements addAll");
        equal("　　甲页", io.legado.app.utils.HtmlFormatter.INSTANCE.formatKeepImg("<div>\n <p>甲页</p>\n</div>", null), "content indent without empty trailing line");
        equal("abc", extract("fixture", "@js:java.put('v', 'abc'); java.get('v');"), "variable get overload");
        equal("12345", extract("fixture", "@js:var javaImport = new JavaImporter(); javaImport.importPackage(Packages.java.lang, Packages.javax.crypto.spec, Packages.javax.crypto, Packages.java.util); with(javaImport) { function decode(content) { var ivEncData = Base64.getDecoder().decode(String(content)); var key = SecretKeySpec(String('242ccb8230d709e1').getBytes(), 'AES'); var iv = IvParameterSpec(Arrays.copyOfRange(ivEncData, 0, 16)); var chipher = Cipher.getInstance('AES/CBC/PKCS5Padding'); chipher.init(2, key, iv); return String(chipher.doFinal(Arrays.copyOfRange(ivEncData, 16, ivEncData.length))); } } java.put('bid', '12345'); params={'id':String(java.get('bid'))}; params['id'];"), "qimao complex script");
        equal("星空", extract("<h1>星空</h1>", "@put:{\"v\":\"@js:'{value}'\"}@XPath://h1/text()"), "put before XPath with nested JS braces");
        equal("@put:{not-json}", extract("fixture", "@js:'@put:{not-json}';"), "literal put syntax inside JavaScript");
        equal("", extract("<h1>星空</h1>", "a.missing@href"), "missing link is not an invented URL");
        try { extract("fixture", "@put:{\"broken\":\"value\""); throw new AssertionError("Truncated put object accepted"); }
        catch (IllegalArgumentException expected) { /* expected */ }
        equal("true", extract("fixture", "@js:var J = new JavaImporter(java.lang.String); with(J){ String.valueOf('true'); }"), "restricted JavaImporter");
        equal("YWJj", extract("fixture", "@js:Packages.java.util.Base64.getEncoder().encodeToString(new Packages.java.lang.String('abc').getBytes('UTF-8'));"), "Java Base64");
        equal("900150983cd24fb0d6963f7d28e17f72", extract("fixture", "@js:var d=Packages.java.security.MessageDigest.getInstance('MD5').digest(new Packages.java.lang.String('abc').getBytes('UTF-8')); var out=''; for(var i=0;i<d.length;i++) out+=('0'+((d[i]+256)%256).toString(16)).slice(-2); out;"), "Java digest and byte array");
        denied("java.readTxtFile('C:/Windows/win.ini');");
        denied("java.getClass().forName('java.lang.Runtime');");
        denied("getClass(java).forName('java.lang.Runtime');");
        denied("java.base64DecodeToByteArray('YWJj').getClass().forName('java.lang.Runtime');");
        denied("JavaAdapter(Packages.java.lang.Runnable, {run:function(){}});");
        denied("new java.io.File('C:/Windows/win.ini').exists();");
        denied("Packages.java.lang.Runtime.getRuntime();");
        denied("Packages.java.lang.System.getProperty('user.home');");
        denied("java['get(java.lang.String,java.util.Map)']('http://127.0.0.1:1/', {});");
        denied("java.content='changed';");
        denied("org.jsoup.Jsoup.connect('http://127.0.0.1/').get();");
        denied("new org.jsoup.helper.HttpConnection();");
        long start = System.nanoTime();
        denied("while(true){}");
        long elapsed = (System.nanoTime() - start) / 1_000_000;
        if (elapsed < 1900 || elapsed > 10000) throw new AssertionError("Script deadline not enforced: " + elapsed + "ms");
        equal("after-error", extract("fixture", "@js:'after-error';"), "post-error recovery");
        StringWriter calls = new StringWriter();
        Host.install(new BufferedReader(new StringReader(
            "{\"protocol\":1,\"op\":\"hostResult\",\"id\":1,\"ok\":true,\"result\":null}\n"
            + "{\"protocol\":1,\"op\":\"hostResult\",\"id\":2,\"ok\":true,\"result\":\"中文\"}\n")), new PrintWriter(calls));
        equal("中文", extract("fixture", "@js:cache.put('token','中文'); cache.get('token');"), "persistent cache callback");
        if (!calls.toString().contains("cache_put") || !calls.toString().contains("cache_get")) throw new AssertionError("Core cache did not invoke host");
        equal("abc==", CookieStore.INSTANCE.cookieToMap("token=abc==; extra=value").get("token"), "Cookie base64 padding");
        denied("cache.getClass().forName('java.lang.Runtime');");
        denied("cookie.clear();");
        denied("java['get(java.lang.String,java.util.Map)']('https://source.test', {});");
        System.out.println("PASS sandbox negative cases and recovery; no business/source network requests performed.");
    }
}
