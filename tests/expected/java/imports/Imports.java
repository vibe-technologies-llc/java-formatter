package fixtures.imports;

import javax.swing.JPanel;
import java.io.File;
import java.util.Deque;
import java.util.List;
import java.util.Map;
import java.util.Set; // kept: commented
import java.util.concurrent.*;

import static java.lang.Math.max;
import static java.util.Objects.requireNonNull;

/**
 * Mentions {@link Deque} in its documentation.
 */
public class Imports {

    List<File> files;
    Map<String, JPanel> panels;
    ConcurrentMap<String, String> cache;

    int bigger(int a, int b) {
        return max(requireNonNull(a), b);
    }
}
