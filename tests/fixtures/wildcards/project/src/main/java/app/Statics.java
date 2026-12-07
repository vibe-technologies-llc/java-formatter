package app;

import static java.util.Objects.*;

import java.util.*;

class Statics {

    List<String> names;

    boolean missing() {
        return isNull(names);
    }
}
