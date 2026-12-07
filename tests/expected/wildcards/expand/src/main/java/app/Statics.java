package app;

import java.util.List;

import static java.util.Objects.*;

class Statics {

    List<String> names;

    boolean missing() {
        return isNull(names);
    }
}
