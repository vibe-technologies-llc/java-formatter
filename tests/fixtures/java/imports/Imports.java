package fixtures.imports;

import static java.util.Objects.requireNonNull;
import java.util.Map;
import java.util.List;
import javax.swing.JPanel;
import java.util.List;
import java.io.File;
import java.util.concurrent.*;
import java.util.Optional;
import java.util.Set;  // kept: commented
import static java.lang.Math.max;
import java.util.Deque;

/**
 * Mentions {@link Deque} in its documentation.
 */
public class Imports {
    List<File> files;
    Map<String, JPanel> panels;
    ConcurrentMap<String, String> cache;

    int bigger(int a, int b) { return max(requireNonNull(a), b); }
}
