/** The fixture module. */
@Deprecated
open module fixtures.modern {
    requires java.logging;
    requires transitive java.sql;
    uses java.sql.Driver;
}
