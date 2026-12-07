package app;

import java.util.*;
import org.lib.*;

public class Expanding {

    private final List<Widget> widgets = new ArrayList<>();
    private final Map<String, Gadget> gadgets = new HashMap<>();
    private Timer timer;

    /** Returns the widgets; see {@link Collections#unmodifiableList}. */
    List<Widget> widgets() {
        return widgets;
    }
}
