package javaformatter.gradle;

import org.gradle.api.Plugin;
import org.gradle.api.Project;
import org.gradle.api.file.Directory;
import org.gradle.api.file.FileCollection;
import org.gradle.api.plugins.JavaBasePlugin;
import org.gradle.api.plugins.JavaPluginExtension;
import org.gradle.api.provider.Provider;
import org.gradle.api.provider.ProviderFactory;
import org.gradle.api.tasks.SourceSet;
import org.gradle.api.tasks.SourceTask;
import org.gradle.api.tasks.TaskProvider;
import org.gradle.api.tasks.compile.JavaCompile;
import org.gradle.language.base.plugins.LifecycleBasePlugin;

import java.io.File;
import java.nio.file.Path;
import java.util.List;

public final class JavaFormatterPlugin implements Plugin<Project> {
    public static final String EXTENSION_NAME = "javaFormatter";
    public static final String FORMAT_TASK_NAME = "javaFormat";
    public static final String CHECK_TASK_NAME = "javaFormatCheck";

    private static final String FORMATTING_GROUP = "formatting";
    private static final String EXECUTABLE_PROPERTY = "javaFormatter.executable";
    private static final String CHANGED_ONLY_PROPERTY = "javaFormatter.changedOnly";
    private static final String SINCE_PROPERTY = "javaFormatter.since";
    private static final String CHANGED_LINES_ONLY_PROPERTY = "javaFormatter.changedLinesOnly";
    private static final String FORMAT_BEFORE_COMPILE_PROPERTY = "javaFormatter.formatBeforeCompile";
    private static final String VERIFY_ON_CHECK_PROPERTY = "javaFormatter.verifyOnCheck";
    private static final List<String> PROJECT_BUILD_FILES = List.of(
            "build.gradle", "build.gradle.kts", "gradle.properties");
    private static final List<String> ROOT_BUILD_FILES = List.of("settings.gradle", "settings.gradle.kts");
    private static final String VERSION_CATALOG_DIRECTORY = "gradle";
    private static final String VERSION_CATALOG_PATTERN = "*.versions.toml";

    @Override
    public void apply(Project project) {
        JavaFormatterExtension extension = project.getExtensions().create(EXTENSION_NAME, JavaFormatterExtension.class);

        applyConventions(project, extension);

        TaskProvider<JavaFormat> format = project.getTasks().register(FORMAT_TASK_NAME, JavaFormat.class, task -> {
                    task.setGroup(FORMATTING_GROUP);
                    task.setDescription("Formats the project's Java sources and build files with java-formatter.");
                    configure(task, project, extension);
                });
        TaskProvider<JavaFormatCheck> check = project
                .getTasks()
                .register(CHECK_TASK_NAME, JavaFormatCheck.class, task -> {
                    task.setGroup(LifecycleBasePlugin.VERIFICATION_GROUP);
                    task.setDescription(
                            "Fails when java-formatter would change the project's Java sources or build files.");
                    task.getFormatTaskPath().set(taskPath(project, FORMAT_TASK_NAME));
                    task.mustRunAfter(format);
                    configure(task, project, extension);
                });

        project
                .getPlugins()
                .withType(
                        LifecycleBasePlugin.class,
                        plugin -> project
                                .getTasks()
                                .named(LifecycleBasePlugin.CHECK_TASK_NAME)
                                .configure(task -> task.dependsOn(when(extension.getVerifyOnCheck(), check))));
        project.getPlugins().withType(JavaBasePlugin.class, plugin -> wireJava(project, extension, format));
    }

    private static void applyConventions(Project project, JavaFormatterExtension extension) {
        ProviderFactory providers = project.getProviders();

        extension
                .getExecutable()
                .convention(providers.gradleProperty(EXECUTABLE_PROPERTY).orElse(ExecutableLocator.DEFAULT_NAME));
        extension.getChangedOnly().convention(flag(providers, CHANGED_ONLY_PROPERTY, false));
        extension.getSince().convention(providers.gradleProperty(SINCE_PROPERTY));
        extension.getChangedLinesOnly().convention(flag(providers, CHANGED_LINES_ONLY_PROPERTY, false));
        extension.getFormatBeforeCompile().convention(flag(providers, FORMAT_BEFORE_COMPILE_PROPERTY, true));
        extension.getVerifyOnCheck().convention(flag(providers, VERIFY_ON_CHECK_PROPERTY, true));
        extension.getSource().from(buildFiles(project));
    }

    private static Provider<Boolean> flag(ProviderFactory providers, String name, boolean fallback) {
        return providers.gradleProperty(name).map(Boolean::parseBoolean).orElse(fallback);
    }

    private static FileCollection buildFiles(Project project) {
        Directory projectDirectory = project.getLayout().getProjectDirectory();
        FileCollection files = project.files(PROJECT_BUILD_FILES.stream().map(projectDirectory::file).toList());

        if (project != project.getRootProject()) {
            return files;
        }
        return files
                .plus(project.files(ROOT_BUILD_FILES.stream().map(projectDirectory::file).toList()))
                .plus(project.fileTree(VERSION_CATALOG_DIRECTORY, tree -> tree.include(VERSION_CATALOG_PATTERN)));
    }

    private static void configure(JavaFormatterTask task, Project project, JavaFormatterExtension extension) {
        task.getExecutable().set(extension.getExecutable());
        task.getSource().from(extension.getSource());
        task.getPreset().set(extension.getPreset());
        task.getSettings().set(extension.getSettings());
        task.getConfigFile().set(extension.getConfigFile());
        task.getChangedOnly().set(extension.getChangedOnly());
        task.getSince().set(extension.getSince());
        task.getChangedLinesOnly().set(extension.getChangedLinesOnly());
        task.getJobs().set(extension.getJobs());
        task.getProjectDirectory().set(project.getLayout().getProjectDirectory());
    }

    private static void wireJava(Project project, JavaFormatterExtension extension, TaskProvider<JavaFormat> format) {
        JavaPluginExtension java = project.getExtensions().getByType(JavaPluginExtension.class);

        java.getSourceSets().configureEach(
                sourceSet -> extension.getSource().from(handWrittenSources(project, sourceSet)));
        project
                .getTasks()
                .withType(JavaCompile.class)
                .configureEach(compile -> compile.dependsOn(when(extension.getFormatBeforeCompile(), format)));
        project.getTasks().withType(SourceTask.class).configureEach(task -> task.mustRunAfter(format));
    }

    private static Provider<List<File>> handWrittenSources(Project project, SourceSet sourceSet) {
        Provider<Path> buildDirectory = project
                .getLayout()
                .getBuildDirectory()
                .map(directory -> directory.getAsFile().toPath().toAbsolutePath().normalize());

        return buildDirectory.map(
                generated -> sourceSet
                        .getJava()
                        .getSrcDirs()
                        .stream()
                        .filter(directory -> !directory.toPath().toAbsolutePath().normalize().startsWith(generated))
                        .toList());
    }

    private static Provider<List<Object>> when(Provider<Boolean> enabled, TaskProvider<?> task) {
        return enabled.map(on -> on ? List.<Object>of(task) : List.of());
    }

    private static String taskPath(Project project, String taskName) {
        String projectPath = project.getPath();

        return projectPath.equals(":") ? ":" + taskName : projectPath + ":" + taskName;
    }
}
