package javaformatter.gradle;

import org.gradle.testkit.runner.BuildResult;
import org.gradle.testkit.runner.GradleRunner;
import org.gradle.testkit.runner.TaskOutcome;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

class JavaFormatterPluginTest {
    private static final String EXECUTABLE = System.getProperty("javaFormatterExecutable");
    private static final String APP = "src/main/java/demo/App.java";
    private static final String UNFORMATTED = """
        package demo;
        public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
        """;
    private static final String FORMATTED = """
        package demo;

        public class App {

            public static void main(String[] args) {
                int x = 1;

                System.out.println(x);
            }
        }
        """;
    private static final String FORMATTED_TWO_SPACES = """
        package demo;

        public class App {

          public static void main(String[] args) {
            int x = 1;

            System.out.println(x);
          }
        }
        """;
    private static final String FORMATTED_GOOGLE = """
        package demo;

        public class App {
          public static void main(String[] args) {
            int x = 1;

            System.out.println(x);
          }
        }
        """;
    private static final String JAVA_BUILD = """
        plugins {
            id 'java'
            id 'java-formatter'
        }
        """;

    @TempDir
    Path project;

    @TempDir
    Path home;

    @BeforeEach
    void isolateConfiguration() throws IOException {
        write(".editorconfig", "root = true\n");
        write("java-formatter.toml", "root = true\n");
        write("settings.gradle", "rootProject.name = 'demo'\n");
    }

    @Test
    void compileJavaFormatsTheSourcesFirst() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = build("compileJava");

        assertEquals(TaskOutcome.SUCCESS, result.task(":javaFormat").getOutcome());
        assertEquals(TaskOutcome.SUCCESS, result.task(":compileJava").getOutcome());
        assertTrue(
                result.getTasks().indexOf(result.task(":javaFormat")) <
                        result.getTasks().indexOf(result.task(":compileJava")));
        assertTrue(result.getOutput().contains("Reformatted: src/main/java/demo/App.java"), result.getOutput());
        assertEquals(FORMATTED, read(APP));
    }

    @Test
    void checkFailsOnUnformattedSourcesWithoutTouchingThem() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = buildAndFail("javaFormatCheck");

        assertTrue(result.getOutput().contains("Would reformat: src/main/java/demo/App.java"), result.getOutput());
        assertTrue(result.getOutput().contains("Run :javaFormat to format them."), result.getOutput());
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void checkPassesOnceFormatted() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, FORMATTED);

        BuildResult result = build("javaFormatCheck");

        assertEquals(TaskOutcome.SUCCESS, result.task(":javaFormatCheck").getOutcome());
    }

    @Test
    void checkLifecycleRunsTheVerification() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = buildAndFail("check", "-PjavaFormatter.formatBeforeCompile=false");

        assertNull(result.task(":javaFormat"));
        assertEquals(TaskOutcome.FAILED, result.task(":javaFormatCheck").getOutcome());
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void verificationCanBeLeftOutOfCheck() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = build(
                "check", "-PjavaFormatter.formatBeforeCompile=false", "-PjavaFormatter.verifyOnCheck=false");

        assertNull(result.task(":javaFormatCheck"));
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void formattingBeforeCompileCanBeTurnedOffInTheBuild() throws IOException {
        write("build.gradle", JAVA_BUILD + """

            javaFormatter {
                formatBeforeCompile = false
            }
            """);
        write(APP, UNFORMATTED);

        BuildResult result = build("compileJava");

        assertNull(result.task(":javaFormat"));
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void settingsReachTheFormatter() throws IOException {
        write("build.gradle", JAVA_BUILD + """

            javaFormatter {
                settings.put('indent-width', '2')
            }
            """);
        write(APP, UNFORMATTED);

        build("javaFormat");

        assertEquals(FORMATTED_TWO_SPACES, read(APP));
    }

    @Test
    void kotlinDslConfiguresThePreset() throws IOException {
        write("build.gradle.kts", """
            plugins {
                java
                id("java-formatter")
            }

            javaFormatter {
                preset = "google"
            }
            """);
        write(APP, UNFORMATTED);

        build("javaFormat");

        assertEquals(FORMATTED_GOOGLE, read(APP));
    }

    @Test
    void buildFilesAreFormatted() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write("gradle.properties", "org.gradle.caching   =  true\n");
        write("gradle/libs.versions.toml", "[versions]\njunit   =   \"6.1.3\"\n");

        build("javaFormat");

        assertEquals("org.gradle.caching=true\n", read("gradle.properties"));
        assertEquals("[versions]\njunit = \"6.1.3\"\n", read("gradle/libs.versions.toml"));
    }

    @Test
    void generatedSourcesAreLeftAlone() throws IOException {
        String generated = "build/generated/demo/demo/Generated.java";

        write("build.gradle", JAVA_BUILD + """

            sourceSets.main.java.srcDir('build/generated/demo')
            """);
        write(APP, UNFORMATTED);
        write(generated, UNFORMATTED.replace("App", "Generated"));

        build("javaFormat");

        assertEquals(FORMATTED, read(APP));
        assertEquals(UNFORMATTED.replace("App", "Generated"), read(generated));
    }

    @Test
    void worksWithoutTheJavaPlugin() throws IOException {
        write("build.gradle", "plugins {\n    id 'java-formatter'\n}\n");
        write("gradle.properties", "org.gradle.caching   =  true\n");
        write(APP, UNFORMATTED);

        build("javaFormat");

        assertEquals("org.gradle.caching=true\n", read("gradle.properties"));
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void configurationCacheIsReused() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        build("javaFormat", "--configuration-cache");
        write(APP, UNFORMATTED);

        BuildResult reused = build("javaFormat", "--configuration-cache");

        assertTrue(reused.getOutput().contains("Reusing configuration cache."), reused.getOutput());
        assertEquals(FORMATTED, read(APP));
    }

    @Test
    void executableIsFoundOnThePath() throws IOException {
        Path bin = Files.createDirectories(home.resolve("bin"));

        Files.createSymbolicLink(bin.resolve("java-formatter"), Path.of(EXECUTABLE));
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        runner(Map.of("PATH", bin + ":" + System.getenv("PATH")), "javaFormat").build();

        assertEquals(FORMATTED, read(APP));
    }

    @Test
    void missingExecutableFailsWithInstructions() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = runner(
                Map.of("PATH", home.toString()),
                "javaFormat",
                "-PjavaFormatter.executable=missing/java-formatter").buildAndFail();

        assertTrue(
                result.getOutput().contains("java-formatter was not found as 'missing/java-formatter'"),
                result.getOutput());
        assertTrue(result.getOutput().contains("cargo install"), result.getOutput());
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void formatterErrorsFailTheBuild() throws IOException {
        String broken = "class Broken {\n";

        write("build.gradle", JAVA_BUILD);
        write(APP, broken);

        BuildResult result = buildAndFail("javaFormat");

        assertTrue(result.getOutput().contains("java-formatter failed with exit code 2"), result.getOutput());
        assertEquals(broken, read(APP));
    }

    @Test
    void changedOnlyFormatsTheFilesThatDifferFromHead() throws IOException, InterruptedException {
        String other = "src/main/java/demo/Other.java";

        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);
        write(other, UNFORMATTED.replace("App", "Other"));
        git("init");
        git("add", "-A");
        git("commit", "-m", "initial");
        write(APP, UNFORMATTED.replace("int x=1", "int x=2"));

        build("javaFormat", "-PjavaFormatter.changedOnly=true");

        assertEquals(FORMATTED.replace("int x = 1", "int x = 2"), read(APP));
        assertEquals(UNFORMATTED.replace("App", "Other"), read(other));
    }

    @Test
    void sinceFormatsTheFilesChangedAfterTheRevision() throws IOException, InterruptedException {
        String other = "src/main/java/demo/Other.java";

        write("build.gradle", JAVA_BUILD + """

            javaFormatter {
                since = 'base'
            }
            """);
        write(APP, UNFORMATTED);
        git("init");
        git("add", "-A");
        git("commit", "-m", "initial");
        git("branch", "base");
        write(other, UNFORMATTED.replace("App", "Other"));
        git("add", "-A");
        git("commit", "-m", "add other");

        build("javaFormat");

        assertEquals(FORMATTED.replace("App", "Other"), read(other));
        assertEquals(UNFORMATTED, read(APP));
    }

    @Test
    void changedLinesOnlyFormatsTheStatementsThatChanged() throws IOException, InterruptedException {
        String committed = """
            package demo;

            public class App {
              void run() {
                int a=1;
                int b=2;
              }
            }
            """;

        write("build.gradle", JAVA_BUILD);
        write(APP, committed);
        git("init");
        git("add", "-A");
        git("commit", "-m", "initial");
        write(APP, committed.replace("int b=2", "int b=3"));

        build("javaFormat", "-PjavaFormatter.changedLinesOnly=true");

        assertEquals(committed.replace("    int b=2;", "        int b = 3;"), read(APP));
    }

    @Test
    void changedOnlyOutsideARepositoryFailsTheBuild() throws IOException {
        write("build.gradle", JAVA_BUILD);
        write(APP, UNFORMATTED);

        BuildResult result = runner(
                Map.of("GIT_CEILING_DIRECTORIES", project.getParent().toString()),
                "javaFormat",
                "-PjavaFormatter.changedOnly=true",
                "-PjavaFormatter.executable=" + EXECUTABLE).buildAndFail();

        assertTrue(result.getOutput().contains("not inside a git repository"), result.getOutput());
        assertEquals(UNFORMATTED, read(APP));
    }

    private void git(String... arguments) throws IOException, InterruptedException {
        List<String> command = new ArrayList<>(
                List.of(
                        "git",
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.invalid",
                        "-c",
                        "commit.gpgsign=false",
                        "-c",
                        "init.defaultBranch=main"));

        command.addAll(List.of(arguments));

        ProcessBuilder builder = new ProcessBuilder(command);

        builder.directory(project.toFile());
        builder.environment().put("GIT_CONFIG_GLOBAL", "/dev/null");
        builder.environment().put("GIT_CONFIG_NOSYSTEM", "1");
        builder.redirectErrorStream(true);
        builder.redirectOutput(ProcessBuilder.Redirect.DISCARD);

        assertEquals(0, builder.start().waitFor(), "git " + List.of(arguments) + " failed");
    }

    private BuildResult build(String... arguments) {
        return runner(Map.of(), withExecutable(arguments)).build();
    }

    private BuildResult buildAndFail(String... arguments) {
        return runner(Map.of(), withExecutable(arguments)).buildAndFail();
    }

    private static String[] withExecutable(String... arguments) {
        List<String> all = new ArrayList<>(List.of(arguments));

        all.add("-PjavaFormatter.executable=" + EXECUTABLE);
        return all.toArray(String[]::new);
    }

    private GradleRunner runner(Map<String, String> environment, String... arguments) {
        Map<String, String> isolated = new HashMap<>(
                Map.of(
                        "PATH",
                        System.getenv("PATH"),
                        "HOME",
                        home.toString(),
                        "XDG_CONFIG_HOME",
                        home.resolve(".config").toString()));
        List<String> all = new ArrayList<>(List.of(arguments));

        isolated.putAll(environment);
        all.add("--stacktrace");
        all.add("--warning-mode=fail");
        return GradleRunner.create()
                .withProjectDir(project.toFile())
                .withPluginClasspath()
                .withEnvironment(isolated)
                .withArguments(all);
    }

    private void write(String relative, String content) throws IOException {
        Path file = project.resolve(relative);

        Files.createDirectories(file.getParent());
        Files.writeString(file, content);
    }

    private String read(String relative) throws IOException {
        return Files.readString(project.resolve(relative));
    }
}
