#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusServiceWatcher>
#include <QDir>
#include <QApplication>
#include <QFileInfo>
#include <QIcon>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QProcess>
#include <QQuickStyle>
#include <QTimer>
#include <QUrl>

class MouseController : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QVariantMap state READ state NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap preferences READ preferences NOTIFY preferencesChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString message READ message NOTIFY messageChanged)
    Q_PROPERTY(bool failed READ failed NOTIFY messageChanged)
    Q_PROPERTY(QString diagnostic READ diagnostic NOTIFY diagnosticChanged)
    Q_PROPERTY(QVariantMap mhubPreview READ mhubPreview NOTIFY mhubPreviewChanged)

public:
    explicit MouseController(QObject *parent = nullptr) : QObject(parent)
    {
        auto bus = QDBusConnection::sessionBus();
        bus.connect(service, path, service, QStringLiteral("StatusChanged"),
                    this, SLOT(receiveStatus(QString)));
        auto *watcher = new QDBusServiceWatcher(service, bus,
            QDBusServiceWatcher::WatchForOwnerChange, this);
        connect(watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
                [this](const QString &, const QString &, const QString &owner) {
            if (owner.isEmpty()) {
                m_state = {{QStringLiteral("connected"), false},
                           {QStringLiteral("error"), tr("Mouse service disconnected")}};
                emit stateChanged();
            } else if (!m_busy) {
                refresh();
                loadPreferences();
            }
        });
        auto *timer = new QTimer(this);
        timer->setInterval(60000);
        connect(timer, &QTimer::timeout, this, [this] {
            if (!m_busy)
                call(QStringLiteral("GetStatus"));
        });
        timer->start();
        QTimer::singleShot(0, this, [this] {
            refresh();
            loadPreferences();
        });
    }

    QVariantMap state() const { return m_state; }
    QVariantMap preferences() const { return m_preferences; }
    bool busy() const { return m_busy; }
    QString message() const { return m_message; }
    bool failed() const { return m_failed; }
    QString diagnostic() const { return m_diagnostic; }
    QVariantMap mhubPreview() const { return m_mhubPreview; }

    Q_INVOKABLE void refresh()
    {
        if (!m_busy)
            call(QStringLiteral("Refresh"), {}, true);
    }

    Q_INVOKABLE void run(const QVariantList &arguments)
    {
        if (m_busy)
            return;
        const QVariantMap request{{QStringLiteral("args"), arguments},
                                  {QStringLiteral("cwd"), QDir::currentPath()}};
        const bool diagnostics = !arguments.isEmpty()
            && (arguments.first() == QStringLiteral("log")
                || arguments.first() == QStringLiteral("devices")
                || arguments.first() == QStringLiteral("show"));
        call(QStringLiteral("Run"), encode(request), true, diagnostics);
    }

    Q_INVOKABLE void setPreferences(bool notifications, int interval)
    {
        if (!m_busy)
            call(QStringLiteral("SetPreferences"),
                 encode({{QStringLiteral("notifications"), notifications},
                         {QStringLiteral("interval_seconds"), interval}}), true);
    }

    Q_INVOKABLE QString localPath(const QUrl &url) const { return url.toLocalFile(); }

    Q_INVOKABLE void inspectMhubProfile(const QUrl &url)
    {
        if (m_mhubPreview.value(QStringLiteral("loading")).toBool())
            return;
        if (!url.isLocalFile()) {
            m_mhubSource.clear();
            setMhubPreview({{QStringLiteral("error"), tr("Choose a local M HUB JSON file.")}});
            return;
        }
        m_mhubSource = url.toLocalFile();
        setMhubPreview({{QStringLiteral("loading"), true}});
        auto *process = new QProcess(this);
        const auto sibling = QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("mchose"));
        process->setProgram(QFileInfo::exists(sibling) ? sibling : QStringLiteral("mchose"));
        process->setArguments({QStringLiteral("inspect-mhub-profile"), m_mhubSource});
        connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
            if (error == QProcess::FailedToStart) {
                setMhubPreview({{QStringLiteral("error"), tr("Could not start the profile inspector.")}});
                process->deleteLater();
            }
        });
        connect(process, &QProcess::finished, this, [this, process](int code, QProcess::ExitStatus status) {
            const auto output = decode(QString::fromUtf8(process->readAllStandardOutput()));
            const auto error = QString::fromUtf8(process->readAllStandardError()).trimmed();
            process->deleteLater();
            if (status == QProcess::NormalExit && code == 0 && output.contains(QStringLiteral("settings"))) {
                setMhubPreview(output);
            } else {
                setMhubPreview({{QStringLiteral("error"),
                    error.isEmpty() ? tr("Could not preview this profile.") : error}});
            }
        });
        process->start();
    }

    Q_INVOKABLE void applyMhubProfile(int slot, const QString &link)
    {
        if (m_busy || slot < 0 || slot > 2 || m_mhubSource.isEmpty() || !m_mhubPreview.contains(QStringLiteral("settings")))
            return;
        run({QStringLiteral("apply-mhub-profile"), QString::number(slot), link,
             QStringLiteral("--"), m_mhubSource, encode(m_mhubPreview)});
        setMessage(tr("Applying to onboard slot %1. Keep the mouse awake until the result appears.").arg(slot + 1), false);
    }

signals:
    void stateChanged();
    void preferencesChanged();
    void busyChanged();
    void messageChanged();
    void diagnosticChanged();
    void mhubPreviewChanged();

private slots:
    void receiveStatus(const QString &json)
    {
        m_state = decode(json);
        emit stateChanged();
    }

private:
    static inline const QString service = QStringLiteral("org.mchose.Mouse");
    static inline const QString path = QStringLiteral("/org/mchose/Mouse");
    QVariantMap m_state;
    QVariantMap m_preferences;
    QVariantMap m_mhubPreview;
    QString m_mhubSource;
    QString m_message;
    QString m_diagnostic;
    bool m_busy = false;
    bool m_failed = false;

    static QVariantMap decode(const QString &json)
    {
        return QJsonDocument::fromJson(json.toUtf8()).object().toVariantMap();
    }

    static QString encode(const QVariantMap &data)
    {
        return QString::fromUtf8(QJsonDocument::fromVariant(data).toJson(QJsonDocument::Compact));
    }

    void loadPreferences() { call(QStringLiteral("GetPreferences")); }

    void setMhubPreview(const QVariantMap &preview)
    {
        m_mhubPreview = preview;
        emit mhubPreviewChanged();
    }

    void setMessage(const QString &message, bool failed)
    {
        m_message = message;
        m_failed = failed;
        emit messageChanged();
    }

    void call(const QString &method, const QString &input = {}, bool busy = false,
              bool diagnostics = false)
    {
        if (busy) {
            m_busy = true;
            emit busyChanged();
            setMessage({}, false);
        }
        auto message = QDBusMessage::createMethodCall(service, path, service, method);
        if (!input.isNull())
            message << input;
        auto *watcher = new QDBusPendingCallWatcher(
            QDBusConnection::sessionBus().asyncCall(message, 90000), this);
        connect(watcher, &QDBusPendingCallWatcher::finished, this,
                [this, method, busy, diagnostics](QDBusPendingCallWatcher *finished) {
            QDBusPendingReply<QString> reply = *finished;
            finished->deleteLater();
            if (busy) {
                m_busy = false;
                emit busyChanged();
            }
            if (reply.isError()) {
                setMessage(reply.error().message(), true);
                if (method == QStringLiteral("Refresh") || method == QStringLiteral("GetStatus")) {
                    m_state = {{QStringLiteral("connected"), false},
                               {QStringLiteral("error"), reply.error().message()}};
                    emit stateChanged();
                }
                return;
            }
            if (method == QStringLiteral("Run")) {
                const auto result = decode(reply.value());
                const bool failed = result.value(QStringLiteral("code")).toInt() != 0;
                const QString output = result.value(QStringLiteral("stdout")).toString().trimmed();
                const QString error = result.value(QStringLiteral("stderr")).toString().trimmed();
                if (diagnostics) {
                    m_diagnostic = output + (error.isEmpty() ? QString() : QStringLiteral("\n") + error);
                    emit diagnosticChanged();
                }
                setMessage(failed ? error : (diagnostics ? tr("Diagnostics updated") :
                    (output.isEmpty() ? tr("Setting applied") : output)), failed);
                call(QStringLiteral("GetStatus"));
            } else if (method.endsWith(QStringLiteral("Preferences"))) {
                m_preferences = decode(reply.value());
                emit preferencesChanged();
                if (method == QStringLiteral("SetPreferences"))
                    setMessage(tr("Preferences saved"), false);
            } else {
                receiveStatus(reply.value());
            }
        });
    }
};

int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("MCHOSE Mouse"));
    app.setDesktopFileName(QStringLiteral("mchose"));
    app.setWindowIcon(QIcon::fromTheme(QStringLiteral("input-mouse")));
    // Plasma's Qt Quick style uses the active Qt Widgets style and KDE palette.
    // Respect an explicitly selected Qt Quick Controls style on any desktop.
    const auto requestedStyle = qEnvironmentVariable("QT_QUICK_CONTROLS_STYLE");
    if (!requestedStyle.isEmpty()) {
        QQuickStyle::setStyle(requestedStyle);
    } else if (qEnvironmentVariable("XDG_CURRENT_DESKTOP").split(QLatin1Char(':'))
                   .contains(QStringLiteral("KDE"), Qt::CaseInsensitive)) {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
        QQuickStyle::setFallbackStyle(QStringLiteral("Fusion"));
    }
    MouseController controller;
    QQmlApplicationEngine engine;
    engine.setInitialProperties({{QStringLiteral("controller"), QVariant::fromValue(&controller)}});
    engine.load(QUrl(QStringLiteral("qrc:/Main.qml")));
    if (engine.rootObjects().isEmpty())
        return 1;
    return app.exec();
}

#include "main.moc"
