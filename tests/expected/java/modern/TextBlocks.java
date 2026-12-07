package fixtures.modern;

public class TextBlocks {

    static final String QUERY = """
            SELECT id, name
              FROM users
             WHERE active = true
            """;

    String html() {
        return """
               <html>
                   <body>%s</body>
               </html>""".formatted("hi");
    }
}
