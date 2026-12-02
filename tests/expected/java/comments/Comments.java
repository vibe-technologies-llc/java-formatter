/*
 * License header that stays at the top.
 */
package fixtures.comments;

// A comment above the imports.
import java.util.List;

/**
 * Javadoc with an indentation that is
 * not aligned with the class.
 */
public class Comments {
    // Leading comment for a field.
    private int a = 1; // trailing comment
    private int b = /* inline */ 2;

    /* A block comment before a method. */
    void method(
            int x, // first
            int y) {
        // Own line comment in a body.
        int z = x + y; // trailing on a statement

        if (z > 0) { // after the brace
            z--;
        } // after the closing brace
        else {
            z++;
        }
        call(z, /* inline argument */ 3);
        List.of(
                1, // one
                2, // two
                3);
        // Dangling comment at the end of a block.
    }

    void empty() { /* nothing to do */ }

    void call(int a, int b) {}
    // Dangling comment at the end of the class.
}
// Trailing comment at the end of the file.
