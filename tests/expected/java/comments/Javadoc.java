package fixtures.comments;

import java.util.List;
import java.util.Map;

/**
 * Javadoc reflow fixture. This first paragraph is written as several short
 * lines that should be joined and then wrapped again at the configured maximum
 * width, which for this fixture is eighty columns.
 *
 * A second paragraph after two blank lines, which collapse to one.
 *
 * <p>A paragraph opened by a tag on the same line as the text before it, which
 * starts a new paragraph.
 *
 * <P>Upper-case paragraph tags count too, and a tag on a line of its own joins
 * the first word.
 *
 * <h2>A heading stays on its line</h2>
 * Text right after the heading forms its own paragraph and is wrapped like any
 * other paragraph.
 * <pre>
 *   Preformatted   text keeps
 *      its spacing    exactly.
 *
 * @notATag inside pre
 * </pre>
 * <pre>{@code
 * Map<String, List<Integer>> map = Map.of();
 * if (map.isEmpty()) {
 *     return;
 * }
 * }</pre>
 * Prose with a multi-line {@code code span that
 *    crosses a line} keeps both of those lines as they are, while the rest of this paragraph is wrapped.
 * <ul>
 *   <li>A list item that is long enough that it would be wrapped if it were prose, but lists are kept.
 *   <li>Second item
 * </ul>
 * <table>
 *   <caption>Values</caption>
 *   <tr><th>Key</th>   <th>Value</th></tr>
 *   <tr><td>a</td>     <td>1</td></tr>
 * </table>
 * A long URL
 * https://example.com/a/very/long/path/that/cannot/be/broken/anywhere/at/all/index.html
 * stays whole. Mentions of @Override in prose never start a line, even when the
 * line before is nearly full @Deprecated. See
 * {@link java.util.Map#getOrDefault(Object, Object) the getOrDefault method}
 * and {@code a   b} for details.
 *
 * @author Somebody
 * @see java.util.Map#put(Object, Object) the put method, whose description goes
 *     on for a long while yet
 * @since 1.0
 */
public class Javadoc {

    /** One-line Javadoc that fits. */
    private int fits;

    /**
     * A one-line Javadoc that is too long for its line once it is indented, so
     * it is broken over lines.
     */
    private int tooLong;

    /** Extra spaces inside a one-liner collapse. */
    private int spaces;

    /**
     * A multi-line comment that would fit on one line stays on several.
     */
    private int multi;

    /**
     * First paragraph of a one-liner.
     *
     * <p>Second paragraph forces it over several lines.
     */
    private int paragraphs;

    private int trailing; /** A trailing one-line Javadoc is left exactly as it is, however long it happens to be. */

    /**
     * Looks a value up.
     *
     * @param map          the map to search, which can be quite large, so the
     *     description of this parameter wraps
     * @param key          the key
     * @param defaultValue the value to return when the key is missing
     * @return the value, or {@code defaultValue} when there is none
     * @throws NullPointerException     if the map is null
     * @throws IllegalArgumentException if the key is empty
     * @deprecated use {@link Map#getOrDefault(Object, Object)} instead, which
     *     does the same thing directly
     * @custom an unknown tag is wrapped like the others when its text is long
     *     enough to need a second line
     */
    @Deprecated
    public static <K, V> V lookUp(Map<K, V> map, K key, V defaultValue) {
        return map.getOrDefault(key, defaultValue);
    }

    /** @return the count */
    public int count() {
        return fits;
    }

    static class Nested {

        /**
         * Javadoc on a nested member is wrapped to the same maximum width,
         * counting its deeper indentation.
         *
         * @param values the values to sum, given as a list whose elements must
         *     not be null
         */
        static int sum(List<Integer> values) {
            int total = 0;

            for (int value : values) {
                total += value;
            }
            return total;
        }

        class Deeper {

            /**
             * Deeper still, so the same words wrap a little earlier than they
             * did on the class above.
             */
            void deeper() {
            }
        }
    }

    /*
     * A plain block comment whose lines are long enough to be wrapped is left alone, since it is not Javadoc.
     */
    void plain() {
    }

    /*************************************************************************
     * A banner comment is left alone as well, however its lines are written. *
     *************************************************************************/
    void banner() {
    }

    /**
       A Javadoc whose lines do not start with an asterisk is printed as written, since its layout is unknown.
     */
    void unstarred() {
    }

    /// A Markdown documentation comment is left alone, however long its lines happen to be in the source.
    void markdown() {
    }

    /**
     * A multi-line Javadoc that ends on the line of the declaration it
     * documents is still reflowed here.
     */ void inline() {
    }
}
