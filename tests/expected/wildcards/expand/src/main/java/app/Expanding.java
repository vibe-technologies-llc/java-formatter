package app;

import org.lib.Gadget;
import org.lib.Widget;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class Expanding {

    private final List<Widget> widgets = new ArrayList<>();
    private final Map<String, Gadget> gadgets = new HashMap<>();
    private Timer timer;

    /** Returns the widgets; see {@link Collections#unmodifiableList}. */
    List<Widget> widgets() {
        return widgets;
    }
}
